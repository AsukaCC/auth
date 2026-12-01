use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path, process::Command};

pub(crate) fn valid_id(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|v| {
        v.len() == 64
            && v.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Image {
    id: String,
    config: Config,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Config {
    labels: Option<HashMap<String, String>>,
}

fn metadata(id: &str) -> Result<Image> {
    ensure!(valid_id(id), "部署记录中的镜像 ID 无效");
    let out = Command::new("docker")
        .args(["image", "inspect", id])
        .output()?;
    ensure!(out.status.success(), "已记录的镜像不存在或无法检查");
    let mut images: Vec<Image> = serde_json::from_slice(&out.stdout)?;
    ensure!(images.len() == 1 && images[0].id == id, "镜像 ID 不符");
    Ok(images.remove(0))
}

pub(crate) fn rust_version(id: &str) -> Result<Version> {
    let image = metadata(id)?;
    let version = image
        .config
        .labels
        .as_ref()
        .and_then(|labels| labels.get("org.opencontainers.image.version"))
        .context("镜像未记录版本")?;
    ensure!(
        eligible(&image, version, auth_core::SCHEMA_VERSION as u32) && is_server(&image),
        "必须使用与当前结构兼容的 Rust 镜像"
    );
    Ok(Version::parse(version)?)
}
fn is_server(image: &Image) -> bool {
    image
        .config
        .labels
        .as_ref()
        .and_then(|l| l.get("io.authcenter.component"))
        .is_some_and(|v| v == "auth-server")
}

pub(crate) fn verify_agent(id: &str, version: &Version) -> Result<()> {
    let image = metadata(id)?;
    ensure!(
        eligible(
            &image,
            &version.to_string(),
            auth_core::SCHEMA_VERSION as u32
        ) && image
            .config
            .labels
            .as_ref()
            .and_then(|l| l.get("io.authcenter.component"))
            .is_some_and(|v| v == "deploy-agent"),
        "部署代理镜像标记或版本与 Rust 发布包不符"
    );
    Ok(())
}

fn eligible(image: &Image, version: &str, floor: u32) -> bool {
    image.config.labels.as_ref().is_some_and(|l| {
        l.get("io.authcenter.runtime").map(String::as_str) == Some("rust")
            && l.get("io.authcenter.schema-version")
                .and_then(|v| v.parse::<u32>().ok())
                == Some(floor)
            && l.get("org.opencontainers.image.version")
                .map(String::as_str)
                == Some(version)
    })
}

// Read historical records, but never infer a Rust image from its tag or version alone.
pub(crate) fn inspect(root: &Path) -> Result<Option<String>> {
    let d = root.join(".deployment");
    if d.join("operation.lock").try_exists()? {
        return Ok(None);
    }
    candidate(root)
}

pub(crate) fn candidate(root: &Path) -> Result<Option<String>> {
    let d = root.join(".deployment");
    if !d.join("state").try_exists()?
        || d.join("pending").try_exists()?
        || d.join("rust-switch").try_exists()?
        || d.join("rust-apply").try_exists()?
    {
        return Ok(None);
    }
    let state = fs::read_to_string(d.join("state"))?;
    let lines = state.lines().collect::<Vec<_>>();
    ensure!(lines.len() == 4, "部署状态格式不正确");
    let [current, id, previous, prev_id] = lines[..] else {
        unreachable!()
    };
    if previous.is_empty() || previous == "legacy" || current == "legacy" || prev_id == id {
        return Ok(None);
    }
    let floor = fs::read_to_string(d.join("schema-floor"))?
        .trim()
        .parse::<u32>()
        .context("结构保护记录无效")?;
    if floor != auth_core::SCHEMA_VERSION as u32
        || !Version::parse(previous)?
            .cmp_precedence(&Version::parse(current)?)
            .is_lt()
    {
        return Ok(None);
    }
    for (version, id) in [(current, id), (previous, prev_id)] {
        ensure!(
            fs::read_to_string(d.join("versions").join(version).join("image"))?.trim() == id,
            "版本记录与镜像 ID 不符"
        );
        let image = metadata(id)?;
        if !eligible(&image, version, floor) || !is_server(&image) {
            return Ok(None);
        }
    }
    Ok(Some(prev_id.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn go_and_different_schema_are_not_rollback_targets() {
        let mut labels = HashMap::from([
            ("io.authcenter.schema-version".into(), "4".into()),
            ("org.opencontainers.image.version".into(), "2.0.0".into()),
        ]);
        let img = |l| Image {
            id: format!("sha256:{}", "a".repeat(64)),
            config: Config { labels: Some(l) },
        };
        assert!(!eligible(&img(labels.clone()), "2.0.0", 4));
        labels.insert("io.authcenter.runtime".into(), "rust".into());
        let rust = img(labels);
        assert!(eligible(&rust, "2.0.0", 4));
        assert!(!eligible(&rust, "2.0.0", 5));
        assert!(!eligible(&rust, "2.0.1", 4));
        assert!(valid_id(&rust.id));
        assert!(!valid_id("auth-center:latest"));
    }
}
