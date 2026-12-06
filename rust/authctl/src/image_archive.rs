use crate::rollback::valid_id;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path, process::Command};

#[derive(Deserialize)]
struct Descriptor {
    digest: String,
}

#[derive(Deserialize)]
struct Index {
    manifests: Vec<Descriptor>,
}

#[derive(Deserialize)]
struct Manifest {
    config: Descriptor,
}

fn entry(path: &Path, name: &Path) -> Result<Vec<u8>> {
    let mut tar = tar::Archive::new(File::open(path)?);
    let mut found = None;
    for file in tar.entries_with_seek()? {
        let mut file = file?;
        if file.path()?.as_ref() == name {
            ensure!(
                found.is_none() && file.header().entry_type().is_file() && file.size() <= 4 << 20,
                "镜像归档的清单无效"
            );
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            found = Some(bytes);
        }
    }
    found.context("镜像归档缺少 OCI 清单")
}

// Docker's classic store identifies an image by config digest. The containerd
// store can identify the same single-platform image by its manifest digest.
fn alternate_id(path: &Path, recorded: &str) -> Result<String> {
    let index: Index = serde_json::from_slice(&entry(path, Path::new("index.json"))?)?;
    let [descriptor] = index.manifests.as_slice() else {
        anyhow::bail!("发布包必须包含一个平台的镜像");
    };
    let manifest = &descriptor.digest;
    ensure!(valid_id(manifest), "OCI 清单摘要无效");
    let blob = Path::new("blobs/sha256").join(&manifest[7..]);
    let bytes = entry(path, &blob)?;
    ensure!(
        format!("sha256:{:x}", Sha256::digest(&bytes)) == *manifest,
        "OCI 清单摘要不符"
    );
    let config = serde_json::from_slice::<Manifest>(&bytes)?.config.digest;
    ensure!(valid_id(&config), "OCI 镜像配置摘要无效");
    if recorded == manifest {
        Ok(config)
    } else {
        ensure!(recorded == config, "发布记录与镜像清单不符");
        Ok(manifest.clone())
    }
}

fn installed(id: &str) -> Result<bool> {
    let out = Command::new("docker")
        .args(["image", "inspect", "--format", "{{.Id}}", id])
        .output()?;
    Ok(out.status.success() && std::str::from_utf8(&out.stdout)?.trim() == id)
}

pub(crate) fn load(path: &Path, recorded: &str) -> Result<String> {
    ensure!(valid_id(recorded), "镜像 ID 无效");
    ensure!(
        Command::new("docker")
            .args(["load", "-i"])
            .arg(path)
            .status()?
            .success(),
        "导入发布镜像失败"
    );
    if installed(recorded)? {
        return Ok(recorded.to_owned());
    }
    let alternate = alternate_id(path, recorded)?;
    ensure!(installed(&alternate)?, "Docker 无法识别已校验的发布镜像");
    Ok(alternate)
}
