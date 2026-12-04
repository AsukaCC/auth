mod release;
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt, chown},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOCKET: &str = "/run/auth-deploy/agent.sock";
const CTL: &str = "/usr/local/bin/authctl";
type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;
fn err(status: StatusCode, s: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({"error":s})))
}
fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn id(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}
fn key(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}
fn cmd(root: &Path, bin: &str, args: &[&str]) -> Result<String> {
    let o = Command::new(bin).current_dir(root).args(args).output()?;
    ensure!(o.status.success(), "外部状态检查失败");
    Ok(String::from_utf8(o.stdout)?.trim().into())
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Request {
    action: String,
    version: String,
    sha256: String,
    expected_image: String,
    target_image: String,
    idempotency_key: String,
    allow_schema_upgrade: bool,
    actor: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Job {
    id: String,
    request: Request,
    status: String,
    stage: String,
    message: String,
    created_at: u64,
    updated_at: u64,
}
struct Agent {
    root: PathBuf,
    project: String,
    repo: String,
    token: Option<PathBuf>,
    arch: &'static str,
    inner: Mutex<Inner>,
    _lock: File,
}
struct Inner {
    release: Option<release::Release>,
    job: Option<Job>,
    active: bool,
}
type Shared = Arc<Agent>;
impl Agent {
    fn jobs(&self) -> PathBuf {
        self.root.join(".deployment/agent/jobs")
    }
    fn persist(&self, job: &Job) -> Result<()> {
        let dir = self.jobs();
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(&serde_json::to_vec(job)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join(format!("{}.json", job.id)))?;
        File::open(dir)?.sync_all()?;
        Ok(())
    }
    fn status(&self) -> Result<Value> {
        let run = |args: &[&str]| cmd(&self.root, "docker", args);
        let ids = run(&[
            "ps",
            "-aq",
            "--filter",
            &format!("label=com.docker.compose.project={}", self.project),
            "--filter",
            "label=com.docker.compose.service=auth",
        ])?;
        ensure!(ids.lines().count() == 1, "需要单个 Auth 容器");
        let cid = run(&["inspect", "--format", "{{.Image}}", &ids])?;
        ensure!(id(&cid), "镜像 ID 无效");
        let mount = run(&[
            "inspect",
            "--format",
            "{{range .Mounts}}{{if eq .Destination \"/data\"}}{{.Name}}{{end}}{{end}}",
            &ids,
        ])?;
        ensure!(mount == format!("{}_auth-data", self.project), "部署卷不符");
        let info = |image: &str| -> Result<Value> {
            let o = run(&["image", "inspect", image])?;
            let v: Value = serde_json::from_str(&o)?;
            let l = &v[0]["Config"]["Labels"];
            ensure!(
                v[0]["Id"] == image
                    && l["io.authcenter.runtime"] == "rust"
                    && l["io.authcenter.component"] == "auth-server"
                    && l["io.authcenter.schema-version"] == "4",
                "不支持旧运行时或结构"
            );
            Ok(
                json!({"version":l["org.opencontainers.image.version"],"id":image,"schema":4,"runtime":"rust"}),
            )
        };
        let mut current = info(&cid)?;
        let health = run(&[
            "inspect",
            "--format",
            "{{if .State.Running}}{{if .State.Health}}{{.State.Health.Status}}{{end}}{{else}}stopped{{end}}",
            &ids,
        ])?;
        current["health"] = json!(health);
        let state = self.root.join(".deployment");
        let pending = ["pending", "rust-switch", "rust-apply", "rust-update"]
            .iter()
            .any(|n| state.join(n).exists());
        let mut previous = None;
        let managed = if state.join("state").try_exists()? {
            let v = fs::read_to_string(state.join("state"))?;
            let lines: Vec<_> = v.lines().collect();
            ensure!(
                lines.len() == 4 && (lines[1] == cid || pending),
                "发布状态不符"
            );
            if id(lines[3]) {
                previous = info(lines[3]).ok();
            }
            true
        } else {
            false
        };
        let inner = self.inner.lock().unwrap();
        let locked = inner.active || state.join("operation.lock").try_exists()?;
        let v = current["version"]
            .as_str()
            .and_then(|s| semver::Version::parse(s).ok());
        let newer = inner
            .release
            .as_ref()
            .and_then(|r| semver::Version::parse(&r.manifest.version).ok())
            .zip(v.as_ref())
            .is_some_and(|(n, v)| n.cmp_precedence(v).is_gt());
        let can_rollback = previous
            .as_ref()
            .and_then(|p| semver::Version::parse(p["version"].as_str()?).ok())
            .zip(v.as_ref())
            .is_some_and(|(p, v)| p.cmp_precedence(v).is_lt())
            && fs::read_to_string(state.join("schema-floor")).is_ok_and(|s| s.trim() == "4");
        Ok(
            json!({"connected":true,"enabled":true,"current":current,"previous":previous,"managed":managed,"pending":pending,"locked":locked,"rollback_allowed":can_rollback&&!pending&&!locked,"update_available":newer&&managed&&health=="healthy"&&!pending&&!locked,"repository":self.repo,"platform":format!("linux-{}",self.arch),"job":inner.job,"release":inner.release,"message":if v.is_none() {"当前镜像没有可比较的版本号，可检查正式发布。"} else {""}}),
        )
    }
    fn step(&self, j: &mut Job, status: &str, stage: &str, message: &str) -> Result<()> {
        j.status = status.into();
        j.stage = stage.into();
        j.message = message.into();
        j.updated_at = timestamp();
        self.persist(j)?;
        self.inner.lock().unwrap().job = Some(j.clone());
        Ok(())
    }
    fn execute(&self, j: &mut Job, release: Option<release::Release>) -> Result<()> {
        self.step(j, "running", "preflight", "正在核对部署状态")?;
        let r = j.request.clone();
        let s = self.status()?;
        ensure!(s["current"]["id"] == r.expected_image, "当前镜像已变化");
        let mut cmd = Command::new(CTL);
        cmd.current_dir(&self.root)
            .env("AUTH_EXPECT_CURRENT_ID", &r.expected_image);
        match r.action.as_str() {
            "update" => {
                self.step(j, "running", "download", "正在下载并校验发布包")?;
                let release = release.context("缺少发布清单")?;
                let id = release::stage(&self.root, &self.repo, &release, self.token.as_deref())?;
                cmd.arg("update")
                    .arg(&self.root)
                    .arg(&release.manifest.version)
                    .env("AUTH_EXPECT_TARGET_ID", id);
            }
            "rollback" => {
                cmd.arg("rollback")
                    .arg(&self.root)
                    .env("AUTH_EXPECT_PREVIOUS_ID", &r.target_image);
            }
            "recover" => {
                cmd.arg(if self.root.join(".deployment/rust-update").exists() {
                    "recover-update"
                } else {
                    "recover-switch"
                })
                .arg(&self.root);
            }
            _ => anyhow::bail!("不支持的操作"),
        }
        self.step(j, "running", "deploy", "正在停服备份并切换 Rust 镜像")?;
        ensure!(cmd.status()?.success(), "部署失败，请查看宿主机恢复记录");
        let s = self.status()?;
        ensure!(
            s["pending"] == false && s["current"]["health"] == "healthy",
            "未确认部署健康"
        );
        Ok(())
    }
}
async fn status(State(a): State<Shared>) -> Reply {
    tokio::task::spawn_blocking(move || a.status())
        .await
        .ok()
        .and_then(Result::ok)
        .map(Json)
        .ok_or_else(|| err(StatusCode::SERVICE_UNAVAILABLE, "无法确认 Rust 部署状态"))
}
async fn check(State(a): State<Shared>) -> Reply {
    tokio::task::spawn_blocking(move || {
        let r = release::check(&a.repo, a.arch, a.token.as_deref())
            .map_err(|e| err(StatusCode::BAD_GATEWAY, release::check_message(&e)))?;
        let result = json!(r);
        a.inner.lock().unwrap().release = Some(r);
        Ok(Json(result))
    })
    .await
    .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "检查任务中断"))?
}
async fn create(
    State(a): State<Shared>,
    Json(r): Json<Request>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    tokio::task::spawn_blocking(move || {
        ensure!(
            key(&r.idempotency_key) && id(&r.expected_image) && key(&r.actor),
            "参数无效"
        );
        let path = a.jobs().join(format!("{}.json", r.idempotency_key));
        let s = a.status()?;
        let mut inner = a.inner.lock().unwrap();
        if path.try_exists()? {
            let j: Job = serde_json::from_reader(File::open(path)?)?;
            ensure!(j.request == r, "幂等键已用于其他操作");
            return Ok((StatusCode::OK, Json(json!(j))));
        }
        ensure!(
            !inner.active
                && s["locked"] == false
                && s["managed"] == true
                && s["current"]["id"] == r.expected_image,
            "部署状态已变化或已有任务"
        );
        match r.action.as_str() {
            "rollback" => ensure!(
                s["rollback_allowed"] == true && s["previous"]["id"] == r.target_image,
                "不允许回退"
            ),
            "recover" => ensure!(s["pending"] == true, "没有中断任务"),
            "update" => ensure!(
                s["update_available"] == true
                    && inner.release.as_ref().is_some_and(
                        |v| v.manifest.version == r.version && v.manifest.sha256 == r.sha256
                    ),
                "更新目标已变化"
            ),
            _ => anyhow::bail!("操作无效"),
        };
        let mut j = Job {
            id: r.idempotency_key.clone(),
            request: r,
            status: "queued".into(),
            stage: "preflight".into(),
            message: "已接受任务".into(),
            created_at: timestamp(),
            updated_at: timestamp(),
        };
        a.persist(&j)?;
        inner.active = true;
        inner.job = Some(j.clone());
        let release = inner.release.clone();
        drop(inner);
        let result = json!(j);
        std::thread::spawn(move || {
            let res = a.execute(&mut j, release);
            let (status, stage, message) = if res.is_ok() {
                ("succeeded", "done", "操作完成，服务健康")
            } else {
                (
                    "failed",
                    "failed",
                    "操作未完成，请检查宿主机发布状态和恢复记录",
                )
            };
            let _ = a.step(&mut j, status, stage, message);
            a.inner.lock().unwrap().active = false;
        });
        Ok::<_, anyhow::Error>((StatusCode::ACCEPTED, Json(result)))
    })
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or_else(|| {
        err(
            StatusCode::CONFLICT,
            "任务参数无效、部署状态已变化或已有任务",
        )
    })
}
#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--healthcheck" {
        let c = reqwest::Client::builder()
            .unix_socket(SOCKET)
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()?;
        ensure!(
            c.get("http://deploy-agent/healthz").send().await?.status() == 204,
            "代理未就绪"
        );
        return Ok(());
    }
    ensure!(args.is_empty(), "未知参数");
    let root = PathBuf::from(std::env::var_os("AUTH_INSTALL_DIR").context("缺少安装目录")?)
        .canonicalize()?;
    let state = root.join(".deployment/agent");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(state.join("jobs"))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(state.join(".lock"))?;
    lock.try_lock().context("部署代理已在运行")?;
    let project = match fs::read_to_string(root.join(".deployment/project")) {
        Ok(v) => v.trim().into(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => std::env::var("AUTH_PROJECT_NAME")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "auth-center".into()),
        Err(e) => return Err(e.into()),
    };
    ensure!(key(&project), "项目名无效");
    let repo = std::env::var("AUTH_UPDATE_REPOSITORY").unwrap_or_else(|_| "AsukaCC/auth".into());
    let parts: Vec<_> = repo.split('/').collect();
    ensure!(
        parts.len() == 2 && parts.iter().all(|v| key(v)),
        "发布仓库无效"
    );
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => anyhow::bail!("不支持的架构"),
    };
    let a = Arc::new(Agent {
        project,
        repo,
        arch,
        token: std::env::var_os("AUTH_GITHUB_TOKEN_FILE")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
        root,
        _lock: lock,
        inner: Mutex::new(Inner {
            release: None,
            job: None,
            active: false,
        }),
    });
    let mut last: Option<Job> = None;
    for path in fs::read_dir(a.jobs())? {
        let path = path?.path();
        if path.extension().is_some_and(|x| x == "json") {
            let mut j: Job = serde_json::from_reader(File::open(&path)?)?;
            ensure!(
                key(&j.id) && a.jobs().join(format!("{}.json", j.id)) == path,
                "任务文件损坏"
            );
            if matches!(j.status.as_str(), "queued" | "running") {
                j.status = "interrupted".into();
                j.stage = "interrupted".into();
                j.message = "代理曾中断，请检查部署记录".into();
                a.persist(&j)?;
            }
            if last.as_ref().is_none_or(|v| v.updated_at <= j.updated_at) {
                last = Some(j)
            }
        }
    }
    a.inner.lock().unwrap().job = last;
    cmd(
        &a.root,
        "docker",
        &["info", "--format", "{{.ServerVersion}}"],
    )?;
    cmd(&a.root, "docker", &["compose", "version", "--short"])?;
    let path = Path::new(SOCKET);
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    chown(parent, Some(0), Some(10001))?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o750))?;
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                meta.file_type().is_socket()
                    && UnixStream::connect(path)
                        .is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused),
                "socket 路径仍在使用"
            );
            fs::remove_file(path)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let listener = tokio::net::UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    chown(path, Some(10001), Some(10001))?;
    let app = Router::new()
        .route("/healthz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/v2/status", get(status))
        .route("/v2/check", post(check))
        .route("/v2/jobs", post(create))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(a.clone());
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {_=term.recv()=>(),_=tokio::signal::ctrl_c()=>()}
        })
        .await?;
    while a.inner.lock().unwrap().active {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}
