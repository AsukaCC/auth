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
    time::{Duration, Instant},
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<u64>,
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
fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(20 * 60))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Auth-Center-Deploy-Agent/2")
        .build()?)
}

fn fetch(
    client: &Client,
    start: &str,
    method: reqwest::Method,
    accept: &str,
    token_path: Option<&Path>,
    deadline: Option<Instant>,
) -> Result<Response> {
    let mut url = Url::parse(start)?;
    for hop in 0..=5 {
        ensure!(allowed(&url), "发布源地址不受信任");
        let mut r = client
            .request(method.clone(), url.clone())
            .header("Accept", accept);
        if let Some(end) = deadline {
            let remaining = end
                .checked_duration_since(Instant::now())
                .context("检查超时")?;
            r = r.timeout(remaining);
        }
        if hop == 0
            && url.host_str() == Some("api.github.com")
            && let Some(path) = token_path
        {
            r = r.bearer_auth(
                fs::read_to_string(path)
                    .context("无法读取发布源凭据")?
                    .trim(),
            );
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
        match res.status().as_u16() {
            200 => (),
            404 => anyhow::bail!("正式发布或当前平台的发布资源不存在"),
            401 | 403 | 429 => anyhow::bail!("发布源拒绝访问或已限流"),
            _ => anyhow::bail!("发布源返回错误"),
        }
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
    let client = client()?;
    let deadline = Some(Instant::now() + Duration::from_secs(18));
    let get = |url: &str, accept: &str| {
        fetch(&client, url, reqwest::Method::GET, accept, token, deadline)
    };
    if token.is_none() {
        let web = format!("https://github.com/{repo}/releases");
        let head = |url: &str| fetch(&client, url, reqwest::Method::HEAD, "*/*", None, deadline);
        let latest = head(&format!("{web}/latest"))?;
        let version = public_version(repo, latest.url())?;
        let stem = format!("auth-center-{version}-{arch}");
        let base = format!("{web}/download/v{version}/{stem}");
        let m = json(
            get(&format!("{base}.update.json"), "application/octet-stream")?,
            16384,
        )?;
        let bundle = head(&format!("{base}.tar.gz"))?;
        let size = bundle
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
            .context("发布包大小未知")?;
        return validated(m, version, arch, size, None);
    }
    let api = format!("https://api.github.com/repos/{repo}");
    let r: Github = json(
        get(
            &format!("{api}/releases/latest"),
            "application/vnd.github+json",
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
        get(
            &format!("{api}/releases/assets/{}", meta.id),
            "application/octet-stream",
        )?,
        16384,
    )?;
    validated(m, version, arch, tar.size, Some(tar.id))
}

fn public_version<'a>(repo: &str, url: &'a Url) -> Result<&'a str> {
    ensure!(
        allowed(url)
            && url.host_str() == Some("github.com")
            && url.query().is_none()
            && url.fragment().is_none(),
        "发布标签无效"
    );
    let version = url
        .path()
        .strip_prefix(&format!("/{repo}/releases/tag/v"))
        .context("未找到正式发布标签")?;
    let v = semver::Version::parse(version)?;
    ensure!(v.pre.is_empty() && v.build.is_empty(), "需要正式发布版本");
    Ok(version)
}

fn validated(
    m: Manifest,
    version: &str,
    arch: &str,
    size: u64,
    asset_id: Option<u64>,
) -> Result<Release> {
    ensure!(
        m.format == 2
            && m.runtime == "rust"
            && m.schema == 4
            && m.version == version
            && m.platform == format!("linux-{arch}")
            && m.bundle == format!("auth-center-{version}-{arch}.tar.gz")
            && (1..=MAX).contains(&m.size)
            && m.size == size
            && digest_ok(&m.sha256),
        "发布清单与 Rust 安装包不符"
    );
    Ok(Release {
        manifest: m,
        asset_id,
    })
}
pub fn check_message(error: &anyhow::Error) -> &'static str {
    match error.to_string().as_str() {
        "发布源拒绝访问或已限流" => {
            "GitHub 拒绝访问或已限流，请检查仓库读取权限或稍后重试"
        }
        "正式发布或当前平台的发布资源不存在" | "缺少发布资源" | "未找到正式发布标签" => {
            "未找到正式发布或当前平台的安装包与更新清单，请检查发布仓库"
        }
        "无法读取发布源凭据" => "无法读取部署代理配置的 GitHub Token 文件",
        "无法访问发布源" | "检查超时" => "无法连接 GitHub 发布源或检查超时，请稍后重试",
        _ => "无法验证正式 Rust 发布清单，请检查版本、平台与安装包信息",
    }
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
    let url = match r.asset_id {
        Some(id) => format!("https://api.github.com/repos/{repo}/releases/assets/{id}"),
        None => format!(
            "https://github.com/{repo}/releases/download/v{}/{}",
            m.version, m.bundle
        ),
    };
    let response = fetch(
        &client()?,
        &url,
        reqwest::Method::GET,
        "application/octet-stream",
        token,
        None,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accepts_stable_tags_from_the_configured_repository() {
        for (path, valid) in [
            ("owner/app/releases/tag/v2.1.0", true),
            ("owner/other/releases/tag/v2.1.0", false),
            ("owner/app/releases/tag/v2.1.0-rc.1", false),
            ("owner/app/releases", false),
        ] {
            let url = Url::parse(&format!("https://github.com/{path}")).unwrap();
            assert_eq!(public_version("owner/app", &url).is_ok(), valid);
        }
    }
}
