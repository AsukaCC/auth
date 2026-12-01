use super::*;
use axum::{
    body::Body,
    http::{Method, Uri},
};
use std::path::{Component, Path};

fn is_page(path: &str) -> bool {
    if let Some(id) = path.strip_prefix("/admin/users/") {
        return id.len() == 22
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    }
    matches!(
        path,
        "/" | "/index.html"
            | "/forgot-password"
            | "/reset-password"
            | "/account-appeal"
            | "/oauth/complete"
            | "/overview"
            | "/sessions"
            | "/security"
            | "/profile"
            | "/applications"
            | "/keys"
            | "/admin/analytics"
            | "/admin/users"
            | "/admin/oauth"
            | "/admin/mail"
            | "/admin/appeals"
            | "/admin/deployment"
            | "/audit"
            | "/docs"
    )
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
pub(super) async fn serve(
    State(s): State<App>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
) -> Response {
    if uri.path().starts_with("/api/") || uri.path().starts_with("/v1/") {
        return Error::NotFound("接口不存在").into_response();
    }
    if method != Method::HEAD && method != Method::GET {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
        )
            .into_response();
    }
    let head = method == Method::HEAD;
    let root = s.web_dir;
    let origin = s.origin;
    let file=tokio::task::spawn_blocking(move||->Option<(Vec<u8>,String,bool)>{let path=percent_encoding::percent_decode_str(uri.path()).decode_utf8().ok()?;let site=format!("{origin}/");
        match path.as_ref(){"/robots.txt"=>return Some((format!("User-agent: *\nAllow: /$\nDisallow: /api/\nDisallow: /v1/\nDisallow: /health\nDisallow: /*?\n\nSitemap: {site}sitemap.xml\n").into_bytes(),"text/plain; charset=utf-8".into(),false)),"/sitemap.xml"=>return Some((format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>{}</loc></url></urlset>",xml(&site)).into_bytes(),"application/xml; charset=utf-8".into(),false)),_=>()}
        let index=is_page(&path);let rel=if index{"index.html"}else{path.strip_prefix('/')?};if Path::new(rel).components().any(|c|!matches!(c,Component::Normal(_))){return None}
        let root=root.canonicalize().ok()?;let target=root.join(rel).canonicalize().ok()?;if !target.starts_with(root)||!target.is_file(){return None}
        if !index {let content_type=if rel=="site.webmanifest"{"application/manifest+json".into()}else{mime_guess::from_path(&target).first_or_octet_stream().to_string()};return Some((std::fs::read(target).ok()?,content_type,false))}
        let mut html=std::fs::read_to_string(target).ok()?;let private=uri.query().is_some()||path!="/"||console_cookie(&h).is_some();if private{html=html.replace("name=\"robots\" content=\"index, follow\"","name=\"robots\" content=\"noindex, nofollow, noarchive\"");}
        let schema=json!({"@context":"https://schema.org","@type":"WebApplication","name":"Auth Center","url":site,"applicationCategory":"SecurityApplication","operatingSystem":"Web","inLanguage":"zh-CN","image":format!("{site}social-preview.png")}).to_string().replace('<',"\\u003c");let esc=xml(&site);
        html=html.replace("<!-- auth:seo -->",&format!(r#"<link rel="canonical" href="{esc}"/><meta property="og:url" content="{esc}"/><meta property="og:image" content="{esc}social-preview.png"/><meta property="og:image:type" content="image/png"/><meta name="twitter:image" content="{esc}social-preview.png"/><script type="application/ld+json">{schema}</script>"#));Some((html.into_bytes(),"text/html; charset=utf-8".into(),private))
    }).await;
    let Ok(Some((bytes, mime, private))) = file else {
        return (
            StatusCode::NOT_FOUND,
            [("x-robots-tag", "noindex, nofollow")],
        )
            .into_response();
    };
    let mut b = Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, bytes.len());
    if private {
        b = b.header("x-robots-tag", "noindex, nofollow, noarchive")
    }
    b.body(if head {
        Body::empty()
    } else {
        Body::from(bytes)
    })
    .unwrap()
}
