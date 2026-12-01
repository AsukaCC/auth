//! Host-only data step for an offline Linux Docker installation. Does not stop,
//! start, retag or delete containers, and does not claim deployment success.
use crate::rollback::{rust_version, valid_id, verify_agent};
use anyhow::{Context, Result, ensure};
use auth_core::cutover::{migrate_offline, resume_forward};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct HostLock(PathBuf);
impl Drop for HostLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}
fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    ensure!(path.canonicalize()? == path, "安装状态目录不能是符号链接");
    Ok(())
}
fn guard(state: &Path) -> Result<(HostLock, File)> {
    private_dir(state)?;
    let op = state.join("operation.lock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&op)
        .context("发布锁已存在，不能并发迁移")?;
    let lock = HostLock(op);
    ensure!(
        !state.join("pending").try_exists()?,
        "请先处理旧版未完成的发布任务"
    );
    let agent = state.join("agent");
    private_dir(&agent)?;
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(agent.join(".lock"))?;
    f.try_lock().context("请先停止部署代理")?;
    if agent.join("jobs").try_exists()? {
        for entry in fs::read_dir(agent.join("jobs"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let job: serde_json::Value = serde_json::from_reader(File::open(path)?)?;
                ensure!(
                    matches!(
                        job["status"].as_str(),
                        Some("failed" | "interrupted" | "succeeded")
                    ),
                    "存在未完成或无法识别的部署任务"
                );
            }
        }
    }
    Ok((lock, f))
}
fn output(args: &[&str]) -> Result<String> {
    let o = Command::new("docker").args(args).output()?;
    ensure!(o.status.success(), "无法核实本机 Docker 部署状态");
    Ok(String::from_utf8(o.stdout)?.trim().into())
}
fn agent_image(root: &Path, version: &Version) -> Result<String> {
    let id = fs::read_to_string(root.join("deploy-agent/image.id"))?;
    ensure!(valid_id(id.trim()), "部署代理镜像 ID 无效");
    let result = Command::new("docker")
        .args(["load", "-i"])
        .arg(root.join("deploy-agent/image.tar"))
        .stdout(Stdio::null())
        .status()?;
    ensure!(result.success(), "不能导入安装包中的 Rust 部署代理");
    verify_agent(id.trim(), version)?;
    Ok(id.trim().into())
}
fn start_agent(root: &Path, project: &str, image: &str, agent: &str) -> Result<()> {
    let status = Command::new("docker")
        .current_dir(root)
        .env("AUTH_IMAGE", image)
        .env("AUTH_DEPLOY_AGENT_IMAGE", agent)
        .args([
            "compose",
            "--project-name",
            project,
            "--env-file",
            ".env",
            "--project-directory",
            ".",
            "-f",
            "compose.yaml",
            "up",
            "-d",
            "--no-deps",
            "--no-build",
            "--pull",
            "never",
            "--wait",
            "--wait-timeout",
            "90",
            "deploy-agent",
        ])
        .status()?;
    ensure!(
        status.success(),
        "部署代理未就绪，请保留当前 Rust 版本并重试激活"
    );
    Ok(())
}
pub(crate) fn image_tar(root: &Path, version: &Version) -> Result<String> {
    let release = root.join("packages").join(version.to_string());
    let meta = fs::read_to_string(release.with_file_name(format!("{version}.meta")))?;
    let fields: Vec<_> = meta.lines().collect();
    ensure!(
        fields.len() == 3 && valid_id(fields[0]) && fields[2] == "4",
        "安装包记录无效"
    );
    let path = release.with_file_name(format!("{version}.tar"));
    let mut hash = Sha256::new();
    io::copy(&mut File::open(&path)?, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == fields[1],
        "安装包摘要不符"
    );
    let result = Command::new("docker")
        .args(["load", "-i"])
        .arg(path)
        .stdout(Stdio::null())
        .status()?;
    ensure!(
        result.success() && rust_version(fields[0])? == *version,
        "目标镜像版本、结构或运行时不符"
    );
    Ok(fields[0].into())
}
pub(crate) fn run(root: &Path, volume: &Path, activate: bool) -> Result<()> {
    let root = root.canonicalize()?;
    let volume = volume.canonicalize()?;
    let state = root.join(".deployment");
    let (_operation, _agent) = guard(&state)?;
    let project = match fs::read_to_string(state.join("project")) {
        Ok(v) => v.trim().to_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::env::var("AUTH_PROJECT_NAME").unwrap_or_else(|_| "auth-center".into())
        }
        Err(e) => return Err(e.into()),
    };
    ensure!(
        project
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && project
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b)),
        "项目名无效"
    );
    let name = format!("{project}_auth-data");
    let mount = output(&["volume", "inspect", "--format", "{{.Mountpoint}}", &name])?;
    ensure!(
        Path::new(&mount)
            .canonicalize()
            .context("需要在 Docker 宿主机访问真实卷挂载点")?
            == volume,
        "数据目录不是本项目的数据卷"
    );
    let install = crate::switch::Install {
        root: root.clone(),
        project: project.clone(),
        volume: name.clone(),
    };
    for name in [
        "compose.yaml",
        "deploy-agent/image.id",
        "deploy-agent/image.tar",
        ".env",
    ] {
        ensure!(root.join(name).is_file(), "缺少完整安装目录文件：{name}");
    }
    let version = Version::parse(fs::read_to_string(root.join("RELEASE"))?.trim())?;
    let agent = agent_image(&root, &version)?;
    let target = image_tar(&root, &version)?;
    let journal = state.join("rust-cutover");
    let apply = state.join("rust-apply");
    let record = format!("{version}\n{target}\n");
    ensure!(
        !state.join("rust-switch").try_exists()?,
        "有未完成的 Rust 镜像切换"
    );
    if apply.try_exists()? {
        ensure!(activate, "有未完成的激活；请使用完整包执行 upgrade-go");
        let pending = fs::read_to_string(&apply)?;
        if pending != record {
            let lines: Vec<_> = pending.lines().collect();
            let [old_version, old_id] = lines[..] else {
                anyhow::bail!("激活记录损坏");
            };
            let old = rust_version(old_id)?;
            ensure!(
                old.to_string() == old_version && version.cmp_precedence(&old).is_gt(),
                "中断后替代目标必须是更高版本的兼容 Rust 镜像"
            );
        }
    }
    let mut already_started = false;
    if activate {
        let (cid, actual) = install.current()?;
        if actual == target {
            ensure!(
                apply.try_exists()? && journal.try_exists()?,
                "此命令只用于首次迁移或恢复激活"
            );
            already_started = true;
        } else {
            let runtime = output(&[
                "image",
                "inspect",
                "--format",
                "{{index .Config.Labels \"io.authcenter.runtime\"}}",
                &actual,
            ])?;
            if runtime == "rust" {
                let prior = rust_version(&actual)?;
                ensure!(
                    apply.try_exists()?
                        && journal.try_exists()?
                        && (fs::read_to_string(&apply)?.lines().nth(1) == Some(&actual)
                            || fs::read_to_string(&journal)?.lines().next() == Some(&actual))
                        && version.cmp_precedence(&prior).is_gt(),
                    "仅可替换中断记录中的 Rust 目标"
                );
            } else {
                ensure!(
                    runtime.is_empty() || runtime == "<no value>" || runtime == "go",
                    "旧运行时不可识别"
                );
            }
            if runtime != "rust" && state.join("state").try_exists()? {
                let old = fs::read_to_string(state.join("state"))?;
                ensure!(
                    old.lines().nth(1) == Some(&actual),
                    "运行镜像与旧记录不一致"
                );
            }
            let dir = state.join("versions").join(version.to_string());
            private_dir(&dir)?;
            if dir.join("image").try_exists()? {
                ensure!(
                    fs::read_to_string(dir.join("image"))?.trim() == target,
                    "同一版本已有不同镜像"
                );
            } else {
                crate::switch::save(&dir.join("image"), &target)?;
            }
            let compose = fs::read_to_string(root.join("compose.yaml"))?;
            if dir.join("compose.yaml").try_exists()? {
                ensure!(
                    fs::read_to_string(dir.join("compose.yaml"))? == compose,
                    "同一版本已有不同部署配置"
                );
            } else {
                crate::switch::save(&dir.join("compose.yaml"), &compose)?;
            }
            let status = Command::new("docker")
                .current_dir(&root)
                .env("AUTH_IMAGE", &target)
                .args([
                    "compose",
                    "--project-name",
                    &project,
                    "--env-file",
                    ".env",
                    "--project-directory",
                    ".",
                    "-f",
                ])
                .arg(dir.join("compose.yaml"))
                .args(["config", "--quiet"])
                .status()?;
            ensure!(status.success(), "Compose 配置无效，未停服");
            crate::switch::save(&apply, &record)?;
            output(&["stop", &cid])?;
        }
    }
    if !already_started {
        ensure!(
            output(&["ps", "-q", "--filter", &format!("volume={name}")])?.is_empty(),
            "仍有运行中的容器挂载数据卷"
        );
    }
    let result = if already_started {
        ensure!(
            fs::read_to_string(&journal)?.lines().next() == Some(&target)
                && fs::read_to_string(state.join("schema-floor"))?.trim() == "4",
            "数据迁移记录与待激活镜像不符"
        );
        Ok(())
    } else if journal.try_exists()? {
        let record = fs::read_to_string(&journal)?;
        let previous = record.lines().next().context("迁移记录缺少目标")?;
        if previous == target {
            migrate_offline(&volume, &root, &target)
        } else {
            ensure!(
                version.cmp_precedence(&rust_version(previous)?).is_gt(),
                "只能向更高版本的兼容 Rust 镜像恢复"
            );
            resume_forward(&volume, &root, previous, &target)
        }
    } else {
        migrate_offline(&volume, &root, &target)
    };
    result.with_context(|| match journal.try_exists() {
        Ok(false) => "未越过迁移边界，原数据库未升级",
        _ => "已进入或无法排除 Rust 迁移边界，禁止启动 Go，请向前恢复",
    })?;
    if activate {
        install.start(&version.to_string(), &target)?;
        crate::switch::save(&state.join("state"), &format!("{record}\n\n"))?;
        crate::switch::save(&state.join("project"), &project)?;
        drop(_agent);
        start_agent(&root, &project, &target, &agent)?;
        fs::remove_file(apply)?;
        File::open(&state)?.sync_all()?;
    }
    Ok(())
}

pub(crate) fn fresh(root: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let state = root.join(".deployment");
    private_dir(&state)?;
    let op = state.join("operation.lock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&op)
        .context("部署已锁定")?;
    let _op = HostLock(op);
    ensure!(root.join(".env").is_file(), "请先准备安装配置");
    let v = Version::parse(fs::read_to_string(root.join("RELEASE"))?.trim())?;
    let image = image_tar(&root, &v)?;
    let agent = agent_image(&root, &v)?;
    let project = std::env::var("AUTH_PROJECT_NAME").unwrap_or_else(|_| "auth-center".into());
    ensure!(
        !project.is_empty()
            && project
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c)),
        "项目名无效"
    );
    let volume = format!("{project}_auth-data");
    let marker = state.join("rust-install");
    let record = format!("{project}\n{v}\n{image}\n{agent}\n");
    if marker.try_exists()? {
        ensure!(
            fs::read_to_string(&marker)? == record,
            "未完成安装的目标与当前包不同"
        );
    } else {
        for name in [
            "pending",
            "state",
            "rust-cutover",
            "schema-floor",
            "rust-apply",
            "initialized",
        ] {
            ensure!(
                !state.join(name).try_exists()?,
                "已有部署记录，不可使用 install"
            );
        }
        let vols = output(&["volume", "ls", "-q"])?;
        ensure!(
            !vols.lines().any(|s| s == volume),
            "已有数据卷，不能重新安装"
        );
        ensure!(
            output(&[
                "ps",
                "-aq",
                "--filter",
                &format!("label=com.docker.compose.project={project}")
            ])?
            .is_empty(),
            "已有容器，不能重新安装"
        );
        crate::switch::save(&marker, &record)?;
    }
    let dir = state.join("versions").join(v.to_string());
    private_dir(&dir)?;
    crate::switch::save(&dir.join("image"), &image)?;
    crate::switch::save(
        &dir.join("compose.yaml"),
        &fs::read_to_string(root.join("compose.yaml"))?,
    )?;
    crate::switch::save(&state.join("schema-floor"), "4\n")?;
    crate::switch::save(&state.join("project"), &project)?;
    let install = crate::switch::Install {
        root: root.clone(),
        volume,
        project: project.clone(),
    };
    start_agent(&root, &project, &image, &agent)?;
    install.start(&v.to_string(), &image)?;
    crate::switch::save(&state.join("state"), &format!("{v}\n{image}\n\n\n"))?;
    fs::remove_file(marker)?;
    File::open(state)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards_legacy_jobs_and_both_locks() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().canonicalize().unwrap().join(".deployment");
        private_dir(&state).unwrap();
        fs::write(state.join("pending"), "1.3.0\n").unwrap();
        assert!(guard(&state).is_err());
        assert!(!state.join("operation.lock").exists());
        fs::remove_file(state.join("pending")).unwrap();
        let (op, agent) = guard(&state).unwrap();
        assert!(guard(&state).is_err());
        drop(op);
        assert!(guard(&state).is_err());
        drop(agent);
        let dir = state.join("agent/jobs");
        private_dir(&dir).unwrap();
        let job = dir.join("example.json");
        for payload in [
            "{}",
            "{",
            r#"{"status":"queued"}"#,
            r#"{"status":"running"}"#,
        ] {
            fs::write(&job, payload).unwrap();
            assert!(guard(&state).is_err());
        }
        fs::write(job, r#"{"status":"succeeded"}"#).unwrap();
        assert!(guard(&state).is_ok());
    }
}
