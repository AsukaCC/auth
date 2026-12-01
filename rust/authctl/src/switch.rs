//! Same-schema Rust rollback. A pending switch can only resume its pinned pair.
use crate::rollback::{candidate, rust_version};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
};

struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}
fn expected(name: &str, id: &str) -> Result<()> {
    if let Some(value) = std::env::var_os(name) {
        ensure!(value == id, "镜像已变化，未执行操作");
    }
    Ok(())
}
pub(crate) fn save(path: &Path, text: &str) -> Result<()> {
    let parent = path.parent().context("无状态目录")?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(text.as_bytes())?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
pub(crate) fn docker(args: &[&str]) -> Result<String> {
    let out = Command::new("docker").args(args).output()?;
    ensure!(out.status.success(), "Docker 状态检查失败");
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}
pub(crate) struct Install {
    pub root: PathBuf,
    pub project: String,
    pub volume: String,
}
impl Install {
    pub fn current(&self) -> Result<(String, String)> {
        let ids = docker(&[
            "ps",
            "-aq",
            "--filter",
            &format!("label=com.docker.compose.project={}", self.project),
            "--filter",
            "label=com.docker.compose.service=auth",
        ])?;
        ensure!(ids.lines().count() == 1, "不是单实例部署");
        let mount = docker(&[
            "inspect",
            "--format",
            "{{range .Mounts}}{{if eq .Destination \"/data\"}}{{.Type}} {{.Name}}{{end}}{{end}}",
            &ids,
        ])?;
        ensure!(
            mount == format!("volume {}", self.volume),
            "实际数据卷与部署记录不同"
        );
        Ok((
            ids.clone(),
            docker(&["inspect", "--format", "{{.Image}}", &ids])?,
        ))
    }
    pub fn backup(&self, image: &str) -> Result<PathBuf> {
        ensure!(
            docker(&["ps", "-q", "--filter", &format!("volume={}", self.volume)])?.is_empty(),
            "数据卷仍在使用"
        );
        let backups = self.root.join("backups");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&backups)?;
        ensure!(backups.canonicalize()? == backups, "备份目录不能是链接");
        let f = tempfile::Builder::new()
            .prefix("rust-switch-")
            .suffix(".tar.gz")
            .tempfile_in(&backups)?;
        let status = Command::new("docker")
            .args([
                "run",
                "--rm",
                "--pull",
                "never",
                "--network",
                "none",
                "--read-only",
                "--cap-drop",
                "ALL",
                "--user",
                "10001:10001",
                "--mount",
                &format!("type=volume,src={},dst=/data,readonly", self.volume),
                "--entrypoint",
                "tar",
                image,
                "-czf",
                "-",
                "-C",
                "/data",
                ".",
            ])
            .stdout(f.reopen()?)
            .status()?;
        ensure!(
            status.success() && f.as_file().metadata()?.len() > 0,
            "停服备份失败"
        );
        f.as_file().sync_all()?;
        let (_, path) = f.keep()?;
        File::open(backups)?.sync_all()?;
        Ok(path)
    }
    pub fn start(&self, version: &str, image: &str) -> Result<()> {
        let compose = self
            .root
            .join(".deployment/versions")
            .join(version)
            .join("compose.yaml");
        ensure!(compose.canonicalize()? == compose, "版本配置路径无效");
        let status = Command::new("docker")
            .current_dir(&self.root)
            .env("AUTH_IMAGE", image)
            .args([
                "compose",
                "--project-name",
                &self.project,
                "--env-file",
                ".env",
                "--project-directory",
                ".",
                "-f",
            ])
            .arg(compose)
            .args([
                "up",
                "-d",
                "--no-deps",
                "--no-build",
                "--pull",
                "never",
                "--wait",
                "--wait-timeout",
                "120",
                "auth",
            ])
            .status()?;
        ensure!(
            status.success(),
            "服务未就绪；保留状态与备份，请检查后执行 recover-switch"
        );
        let (container, actual) = self.current()?;
        ensure!(
            actual == image
                && docker(&[
                    "inspect",
                    "--format",
                    "{{.State.Health.Status}}",
                    &container
                ])? == "healthy",
            "运行结果与目标不符"
        );
        Ok(())
    }
}
pub(crate) fn run(root: &Path, recover: bool) -> Result<()> {
    let root = root.canonicalize()?;
    let state = root.join(".deployment");
    ensure!(state.canonicalize()? == state, "状态目录无效");
    let lock = state.join("operation.lock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&lock)
        .context("部署已锁定")?;
    let _lock = Lock(lock);
    ensure!(
        !state.join("pending").try_exists()?
            && !state.join("rust-apply").try_exists()?
            && !state.join("rust-update").try_exists()?
            && fs::read_to_string(state.join("schema-floor"))?.trim() == "4",
        "存在旧发布任务或结构不兼容"
    );
    let project = fs::read_to_string(state.join("project"))?.trim().to_owned();
    ensure!(
        project
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && project
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c)),
        "项目名无效"
    );
    let install = Install {
        root,
        volume: format!("{project}_auth-data"),
        project,
    };
    let journal = state.join("rust-switch");
    let record = if recover {
        fs::read_to_string(&journal).context("没有待恢复的 Rust 切换")?
    } else {
        candidate(&install.root)?.context("没有可回退的兼容 Rust 版本")?;
        fs::read_to_string(state.join("state"))?
    };
    let items: Vec<_> = record.lines().collect();
    let [from, id, to, target] = items[..] else {
        anyhow::bail!("切换记录格式错误")
    };
    for (v, i) in [(from, id), (to, target)] {
        ensure!(
            rust_version(i)?.to_string() == v
                && fs::read_to_string(state.join("versions").join(v).join("image"))?.trim() == i,
            "镜像与记录不符"
        );
    }
    let current_state = fs::read_to_string(state.join("state"))?;
    let switched = format!("{to}\n{target}\n\n\n");
    ensure!(
        current_state == record || recover && current_state == switched,
        "部署状态与中断记录不符"
    );
    let (cid, actual) = install.current()?;
    expected("AUTH_EXPECT_CURRENT_ID", &actual)?;
    if !recover {
        expected("AUTH_EXPECT_PREVIOUS_ID", target)?;
    }
    ensure!(
        actual == id || recover && actual == target,
        "运行镜像与发布记录不符"
    );
    if !recover {
        save(&journal, &record)?;
    }
    if actual == id {
        docker(&["stop", &cid])?;
        let path = install.backup(id)?;
        println!("已备份到 {}", path.display());
    }
    install.start(to, target)?;
    save(&state.join("state"), &switched)?;
    fs::remove_file(journal)?;
    File::open(&state)?.sync_all()?;
    println!("已切换至 Rust {to}，服务健康，原数据卷未替换。");
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    original: String,
    version: String,
    image: String,
}

pub(crate) fn update(root: &Path, version: Option<&str>) -> Result<()> {
    let root = root.canonicalize()?;
    let state = root.join(".deployment");
    ensure!(state.canonicalize()? == state, "状态目录无效");
    let lock = state.join("operation.lock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&lock)
        .context("部署已锁定")?;
    let _lock = Lock(lock);
    for name in ["pending", "rust-apply", "rust-switch"] {
        ensure!(!state.join(name).try_exists()?, "存在未完成的部署操作");
    }
    ensure!(
        fs::read_to_string(state.join("schema-floor"))?.trim() == "4",
        "需要结构 4 的 Rust 部署"
    );
    let project = fs::read_to_string(state.join("project"))?.trim().to_owned();
    ensure!(
        !project.is_empty()
            && project
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_".contains(&c)),
        "项目名无效"
    );
    let install = Install {
        root,
        volume: format!("{project}_auth-data"),
        project,
    };
    let journal = state.join("rust-update");
    let original = fs::read_to_string(state.join("state"))?;
    let request = if let Some(version) = version {
        ensure!(
            !journal.try_exists()?,
            "存在中断的更新，请使用 recover-update"
        );
        let v = semver::Version::parse(version)?;
        let target = crate::migration::image_tar(&install.root, &v)?;
        expected("AUTH_EXPECT_TARGET_ID", &target)?;
        Update {
            original: original.clone(),
            version: v.to_string(),
            image: target,
        }
    } else {
        serde_json::from_reader(File::open(&journal)?)?
    };
    let lines: Vec<_> = request.original.lines().collect();
    let [from, id, _, _] = lines[..] else {
        anyhow::bail!("部署记录无效")
    };
    let v = rust_version(&request.image)?;
    let prior = rust_version(id)?;
    ensure!(
        prior.to_string() == from
            && v.to_string() == request.version
            && v.cmp_precedence(&prior).is_gt(),
        "只能更新到更高版本的兼容 Rust 镜像"
    );
    let switched = format!("{}\n{}\n{from}\n{id}\n", request.version, request.image);
    ensure!(
        original == request.original || version.is_none() && original == switched,
        "发布状态发生变化"
    );
    let (cid, actual) = install.current()?;
    expected("AUTH_EXPECT_CURRENT_ID", &actual)?;
    ensure!(
        actual == id || version.is_none() && actual == request.image,
        "当前镜像与发布记录不符"
    );
    let dir = state.join("versions").join(&request.version);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    ensure!(dir.canonicalize()? == dir, "版本目录无效");
    for (name, text) in [
        ("image", request.image.clone()),
        (
            "compose.yaml",
            fs::read_to_string(install.root.join("compose.yaml"))?,
        ),
    ] {
        let path = dir.join(name);
        if path.try_exists()? {
            ensure!(
                fs::read_to_string(path)?.trim_end() == text.trim_end(),
                "同一版本已有不同发布记录"
            );
        } else {
            save(&path, &text)?;
        }
    }
    if version.is_some() {
        save(&journal, &serde_json::to_string(&request)?)?;
    }
    if actual == id {
        docker(&["stop", &cid])?;
        install.backup(id)?;
    }
    install.start(&request.version, &request.image)?;
    save(&state.join("state"), &switched)?;
    fs::remove_file(journal)?;
    File::open(state)?.sync_all()?;
    Ok(())
}
