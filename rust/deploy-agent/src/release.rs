use anyhow::{Context, Result, ensure};
use reqwest::{
    Url,
    blocking::{Client, Response},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek},
    path::Path,
    time::Duration,
};

const MAX: u64 = 2 << 30;
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format: u32,
    runtime: String,
    pub version: String,
    pub schema: u32,
    pub platform: String,
    bundle: String,
    pub sha256: String,
    pub size: u64,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Release {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub asset_id: u64,
}
#[derive(Deserialize)]
struct Github {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    size: u64,
}

fn allowed(u: &Url) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port_or_known_default() == Some(443)
        && matches!(
            u.host_str(),
            Some(
                "api.github.com"
                    | "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
fn fetch(repo: &str, path: &str, accept: &str, token_path: Option<&Path>) -> Result<Response> {
    let client = Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(20 * 60))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Auth-Center-Deploy-Agent/2")
        .build()?;
    let mut url = Url::parse(&format!("https://api.github.com/repos/{repo}/{path}"))?;
    for hop in 0..=5 {
        ensure!(allowed(&url), "发布源地址不受信任");
        let mut r = client.get(url.clone()).header("Accept", accept);
        if hop == 0
            && let Some(path) = token_path
        {
            r = r.bearer_auth(fs::read_to_string(path)?.trim());
        }
        let res = r.send().context("无法访问发布源")?;
        if res.status().is_redirection() {
            url = url.join(
                res.headers()
                    .get("Location")
                    .context("缺少重定向地址")?
                    .to_str()?,
            )?;
            continue;
        }
        ensure!(res.status().as_u16() == 200, "发布源返回错误");
        return Ok(res);
    }
    anyhow::bail!("过多重定向")
}
fn json<T: serde::de::DeserializeOwned>(response: Response, limit: u64) -> Result<T> {
    let mut b = Vec::new();
    response.take(limit + 1).read_to_end(&mut b)?;
    ensure!(b.len() as u64 <= limit, "发布元数据过大");
    Ok(serde_json::from_slice(&b)?)
}
pub fn check(repo: &str, arch: &str, token: Option<&Path>) -> Result<Release> {
    let r: Github = json(
        fetch(
            repo,
            "releases/latest",
            "application/vnd.github+json",
            token,
        )?,
        1 << 20,
    )?;
    let version = r.tag_name.strip_prefix('v').context("发布标签无效")?;
    let v = semver::Version::parse(version)?;
    ensure!(
        !r.draft && !r.prerelease && v.pre.is_empty() && v.build.is_empty(),
        "需要正式发布版本"
    );
    let stem = format!("auth-center-{version}-{arch}");
    let asset = |suffix: &str| -> Result<&Asset> {
        let n = format!("{stem}{suffix}");
        let mut a = r.assets.iter().filter(|a| a.name == n);
        let item = a.next().context("缺少发布资源")?;
        ensure!(a.next().is_none() && item.id > 0, "发布资源无效");
        Ok(item)
    };
    let tar = asset(".tar.gz")?;
    let meta = asset(".update.json")?;
    let m: Manifest = json(
        fetch(
            repo,
            &format!("releases/assets/{}", meta.id),
            "application/octet-stream",
            token,
        )?,
        16384,
    )?;
    ensure!(
        m.format == 2
            && m.runtime == "rust"
            && m.schema == 4
            && m.version == version
            && m.platform == format!("linux-{arch}")
            && m.bundle == tar.name
            && (1..=MAX).contains(&m.size)
            && m.size == tar.size
            && digest_ok(&m.sha256),
        "发布清单与 Rust 安装包不符"
    );
    Ok(Release {
        manifest: m,
        asset_id: tar.id,
    })
}
fn digest_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn hash(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut File::open(path)?, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
pub fn stage(root: &Path, repo: &str, r: &Release, token: Option<&Path>) -> Result<String> {
    let m = &r.manifest;
    let tmp = tempfile::tempdir_in(root.join(".deployment/agent"))?;
    let mut f = tempfile::tempfile_in(tmp.path())?;
    let response = fetch(
        repo,
        &format!("releases/assets/{}", r.asset_id),
        "application/octet-stream",
        token,
    )?;
    ensure!(
        io::copy(&mut response.take(m.size + 1), &mut f)? == m.size,
        "安装包大小不符"
    );
    f.rewind()?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h)?;
    ensure!(format!("{:x}", h.finalize()) == m.sha256, "安装包摘要不符");
    f.rewind()?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    let mut total = 0u64;
    let names = [
        format!("auth-center/packages/{}.tar", m.version),
        format!("auth-center/packages/{}.meta", m.version),
        "auth-center/RELEASE".into(),
    ];
    for (index, entry) in tar.entries()?.enumerate() {
        let mut e = entry?;
        let kind = e.header().entry_type();
        let size = e.size();
        total = total.checked_add(size).context("归档大小溢出")?;
        ensure!(
            index < 1000 && total <= 4 << 30 && (kind.is_file() || kind.is_dir()),
            "归档条目无效"
        );
        let path = e.path()?;
        ensure!(
            path.components().all(|c| matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )),
            "归档路径无效"
        );
        if let Some(i) = names.iter().position(|n| Path::new(n) == path) {
            ensure!(
                kind.is_file() && size > 0 && (i == 0 || size < 4096),
                "关键文件无效"
            );
            let mut out = File::create_new(tmp.path().join(i.to_string()))?;
            io::copy(&mut e, &mut out)?;
            out.sync_all()?;
        }
    }
    ensure!(
        fs::read_to_string(tmp.path().join("2"))?.trim() == m.version,
        "包内版本不符"
    );
    let meta = fs::read_to_string(tmp.path().join("1"))?;
    let rows: Vec<_> = meta.lines().collect();
    let [id, sha, "4"] = rows[..] else {
        anyhow::bail!("镜像清单无效")
    };
    ensure!(
        id.strip_prefix("sha256:").is_some_and(digest_ok) && hash(&tmp.path().join("0"))? == sha,
        "镜像清单摘要无效"
    );
    let packages = root.join("packages");
    fs::create_dir_all(&packages)?;
    for (i, ext) in [(0, "tar"), (1, "meta")] {
        let src = tmp.path().join(i.to_string());
        let dst = packages.join(format!("{}.{ext}", m.version));
        match fs::hard_link(&src, &dst) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                ensure!(hash(&src)? == hash(&dst)?, "已存在同名不同内容的包")
            }
            Err(e) => return Err(e.into()),
        }
    }
    File::open(packages)?.sync_all()?;
    Ok(id.into())
}
