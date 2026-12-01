//! Assemble an offline release from independently verified immutable image IDs.
use crate::rollback::{rust_version, verify_agent};
use anyhow::{Context, Result, ensure};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
};

fn hash(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn build(root: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let version = Version::parse(fs::read_to_string(root.join("VERSION"))?.trim())?;
    let platform = std::env::var("AUTH_RELEASE_PLATFORM").unwrap_or_else(|_| "linux/amd64".into());
    let arch = match platform.as_str() {
        "linux/amd64" => "amd64",
        "linux/arm64" => "arm64",
        _ => anyhow::bail!("不支持的平台"),
    };
    let version = version.to_string();
    ensure!(
        !root
            .join(format!("dist/auth-center-{version}-{arch}.tar.gz"))
            .try_exists()?,
        "版本已打包，拒绝覆盖"
    );
    let mut images = Vec::new();
    for (stage, component) in [
        ("server", "auth-center"),
        ("agent", "auth-center-deploy-agent"),
    ] {
        let tag = format!("{component}:{version}-{arch}");
        let result = Command::new("docker")
            .current_dir(&root)
            .args([
                "build",
                "--provenance=false",
                "--platform",
                &platform,
                "--target",
                stage,
                "--build-arg",
                &format!("VERSION={version}"),
                "-t",
                &tag,
                ".",
            ])
            .status()?;
        ensure!(result.success(), "Rust 镜像构建失败");
        images.push(crate::switch::docker(&[
            "image", "inspect", "--format", "{{.Id}}", &tag,
        ])?);
    }
    create(&root, &version, arch, &images[0], &images[1])
}
fn export(id: &str, path: &Path) -> Result<()> {
    ensure!(
        Command::new("docker")
            .args(["save", "-o"])
            .arg(path)
            .arg(id)
            .status()?
            .success(),
        "导出镜像失败"
    );
    Ok(())
}
struct Container(String);
impl Drop for Container {
    fn drop(&mut self) {
        // Only the never-started extraction container and its anonymous volume.
        let _ = Command::new("docker").args(["rm", "-v", &self.0]).output();
    }
}
pub(crate) fn create(
    root: &Path,
    version: &str,
    arch: &str,
    server: &str,
    agent: &str,
) -> Result<()> {
    let v = Version::parse(version)?;
    ensure!(
        v.build.is_empty() && matches!(arch, "amd64" | "arm64"),
        "不支持的版本或架构"
    );
    ensure!(rust_version(server)? == v, "服务镜像版本不符");
    verify_agent(agent, &v)?;
    for (id, component) in [(server, "auth-server"), (agent, "deploy-agent")] {
        let info = Command::new("docker")
            .args([
                "image",
                "inspect",
                "--format",
                "{{.Os}}/{{.Architecture}} {{index .Config.Labels \"io.authcenter.component\"}}",
                id,
            ])
            .output()?;
        ensure!(
            info.status.success()
                && String::from_utf8(info.stdout)?.trim() == format!("linux/{arch} {component}"),
            "镜像平台或组件不符"
        );
    }
    let root = root.canonicalize()?;
    let dist = root.join("dist");
    fs::create_dir_all(&dist)?;
    let name = format!("auth-center-{v}-{arch}");
    let out = dist.join(format!("{name}.tar.gz"));
    let manifest = dist.join(format!("{name}.update.json"));
    ensure!(
        !out.try_exists()? && !manifest.try_exists()?,
        "发布文件已存在，拒绝覆盖"
    );
    let temp = tempfile::tempdir_in(&dist)?;
    let bundle = temp.path().join("auth-center");
    let packages = bundle.join("packages");
    fs::create_dir_all(&packages)?;
    fs::create_dir(bundle.join("deploy-agent"))?;
    let image = packages.join(format!("{v}.tar"));
    export(server, &image)?;
    fs::write(
        packages.join(format!("{v}.meta")),
        format!(
            "{server}\n{}\n{}\n",
            hash(&image)?,
            auth_core::SCHEMA_VERSION
        ),
    )?;
    export(agent, &bundle.join("deploy-agent/image.tar"))?;
    fs::write(bundle.join("deploy-agent/image.id"), format!("{agent}\n"))?;
    fs::write(bundle.join("RELEASE"), format!("{v}\n"))?;
    let c = Command::new("docker")
        .args([
            "create",
            "--network",
            "none",
            "--platform",
            &format!("linux/{arch}"),
            server,
        ])
        .output()?;
    ensure!(c.status.success(), "不能创建提取容器");
    let c = Container(String::from_utf8(c.stdout)?.trim().into());
    let ctl = bundle.join("authctl");
    ensure!(
        Command::new("docker")
            .arg("cp")
            .arg(format!("{}:/app/authctl", c.0))
            .arg(&ctl)
            .status()?
            .success(),
        "宿主机管理程序提取失败"
    );
    fs::set_permissions(&ctl, fs::Permissions::from_mode(0o755))?;
    for file in [".env.docker.example", "compose.yaml", "README.md"] {
        fs::copy(root.join(file), bundle.join(file))?;
    }
    fs::create_dir(bundle.join("docs"))?;
    fs::copy(
        root.join("docs/rust-migration.md"),
        bundle.join("docs/rust-migration.md"),
    )?;
    let archive = temp.path().join("bundle.tar.gz");
    ensure!(
        Command::new("tar")
            .env("COPYFILE_DISABLE", "1")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(temp.path())
            .arg("auth-center")
            .status()?
            .success(),
        "归档失败"
    );
    let m = serde_json::json!({"format":2,"runtime":"rust","version":version,"schema":auth_core::SCHEMA_VERSION,"platform":format!("linux-{arch}"),"bundle":format!("{name}.tar.gz"),"sha256":hash(&archive)?,"size":archive.metadata()?.len()});
    let meta = temp.path().join("update.json");
    fs::write(&meta, serde_json::to_vec(&m)?)?;
    for p in [&archive, &meta] {
        File::open(p)?.sync_all()?;
    }
    fs::hard_link(archive, &out).context("发布包已存在或目录不支持原子发布")?;
    fs::hard_link(meta, manifest)?;
    File::open(dist)?.sync_all()?;
    println!("离线包：{}", out.display());
    Ok(())
}
