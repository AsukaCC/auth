use super::accounts::{self, Login, SessionAction};
use anyhow::{Result, ensure};
use auth_core::{SCHEMA_VERSION, Store, credentials};
use axum::{
    Json, Router,
    extract::{
        ConnectInfo, DefaultBodyLimit, OriginalUri, Request, State, rejection::JsonRejection,
    },
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
mod applications;
mod deployment;
mod insights;
mod oauth;
mod permissions;
mod recovery;
mod security;
mod web;

pub enum Error {
    Mail,
    Internal,
    Unavailable,
    Unauthorized(&'static str),
    Forbidden(&'static str),
    NeedsCode,
    Invalid,
    Limited,
    Conflict(&'static str),
    NotFound(&'static str),
    BadRequest(&'static str),
}
pub type Outcome<T> = std::result::Result<T, Error>;
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Internal
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            Self::Mail => (
                StatusCode::BAD_GATEWAY,
                "邮件发送失败，请检查 SMTP 地址、TLS 和账号授权码",
            ),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "操作失败"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "服务暂不可用"),
            Self::Unauthorized(s) => (StatusCode::UNAUTHORIZED, s),
            Self::Forbidden(s) => (StatusCode::FORBIDDEN, s),
            Self::NeedsCode => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({"error":"请输入验证器验证码或备用恢复码","requires_2fa":true})),
                )
                    .into_response();
            }
            Self::Invalid => (StatusCode::BAD_REQUEST, "请求格式不正确"),
            Self::Conflict(msg) => (StatusCode::CONFLICT, msg),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            Self::Limited => (
                StatusCode::TOO_MANY_REQUESTS,
                "请求过于频繁，请一分钟后重试",
            ),
        };
        (status, Json(json!({"error":msg}))).into_response()
    }
}

type Work = Box<dyn FnOnce(&mut Store) + Send>;
#[derive(Clone)]
struct App {
    agent: Option<reqwest::Client>,
    web_dir: std::path::PathBuf,
    jobs: mpsc::Sender<Work>,
    origin: String,
    secure: bool,
    dummy: Arc<String>,
    limits: Arc<Mutex<HashMap<IpAddr, (Instant, u8)>>>,
}
impl App {
    async fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Store) -> Outcome<T> + Send + 'static,
    ) -> Outcome<T> {
        let (send, recv) = oneshot::channel();
        self.jobs
            .try_send(Box::new(move |store| {
                if !send.is_closed() {
                    let _ = send.send(f(store));
                }
            }))
            .map_err(|_| Error::Unavailable)?;
        recv.await.map_err(|_| Error::Unavailable)?
    }
    fn limit(&self, ip: IpAddr) -> Outcome<()> {
        let mut map = self.limits.lock().map_err(|_| Error::Internal)?;
        let now = Instant::now();
        if map.len() >= 10000 && !map.contains_key(&ip) {
            map.retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(60));
            if map.len() >= 10000 {
                return Err(Error::Limited);
            }
        }
        let bucket = map.entry(ip).or_insert((now, 0));
        if now.duration_since(bucket.0) >= Duration::from_secs(60) {
            *bucket = (now, 0);
        }
        if bucket.1 >= 30 {
            return Err(Error::Limited);
        }
        bucket.1 += 1;
        Ok(())
    }
    fn cookie(&self, value: &str, ttl: i64) -> String {
        format!(
            "auth_session={value}; Path=/; Max-Age={ttl}; HttpOnly; SameSite=Strict{}",
            if self.secure { "; Secure" } else { "" }
        )
    }
}

pub fn router(mut store: Store, public_url: &str, secure: bool) -> Result<Router> {
    let url = url::Url::parse(public_url)?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "AUTH_PUBLIC_URL 无效"
    );
    let (jobs, mut rx) = mpsc::channel::<Work>(128);
    std::thread::Builder::new()
        .name("auth-sqlite".into())
        .spawn(move || {
            while let Some(f) = rx.blocking_recv() {
                f(&mut store);
            }
        })?;
    let state = App {
        agent: std::env::var_os("AUTH_DEPLOY_SOCKET")
            .filter(|p| !p.is_empty())
            .map(|p| {
                reqwest::Client::builder()
                    .unix_socket(std::path::PathBuf::from(p))
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(3))
                    .timeout(Duration::from_secs(22))
                    .build()
            })
            .transpose()?,
        web_dir: std::env::var_os("AUTH_WEB_DIR")
            .map(Into::into)
            .unwrap_or_else(|| "web/dist".into()),
        jobs,
        origin: url.origin().ascii_serialization(),
        secure,
        dummy: Arc::new(credentials::password_hash(&credentials::token())?),
        limits: Default::default(),
    };
    Ok(Router::new()
        .merge(applications::routes())
        .merge(permissions::routes())
        .merge(deployment::routes())
        .merge(insights::routes())
        .merge(oauth::routes())
        .merge(security::routes())
        .merge(recovery::routes())
        .route("/health", get(health))
        .route("/api/health", get(health))
        .route("/healthz", get(health))
        .route("/api/status", get(status))
        .route("/api/auth/login", post(login))
        .route("/v1/auth/login", post(login))
        .route("/api/me", get(session))
        .route("/v1/session", get(session))
        .route("/api/auth/logout", post(session))
        .route("/v1/auth/logout", post(session))
        .route("/api/heartbeat", post(session))
        .route("/v1/session/heartbeat", post(session))
        .fallback(web::serve)
        .layer(DefaultBodyLimit::max(65536))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state))
}
async fn guard(
    State(s): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let headers = req.headers();
    let write = !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    );
    let reject = if write
        && path.starts_with("/api/")
        && (headers
            .get("origin")
            .is_some_and(|o| o != s.origin.as_str())
            || (!headers.contains_key("origin")
                && headers
                    .get("sec-fetch-site")
                    .is_some_and(|h| h == "cross-site")))
    {
        Some(Error::Forbidden("请求来源不受信任"))
    } else if write
        && (path.starts_with("/api/auth/")
            || path.starts_with("/v1/")
            || path.starts_with("/api/2fa/")
            || path == "/api/password"
            || path.starts_with("/api/admin/oauth/")
            || path.starts_with("/api/account/identities/")
            || path == "/api/admin/deployment")
    {
        s.limit(peer.ip()).err()
    } else {
        None
    };
    let noindex = req.uri().query().is_some()
        || path.starts_with("/api/")
        || path.starts_with("/v1/")
        || path.starts_with("/health");
    let mut res = match reject {
        Some(e) => e.into_response(),
        None => next.run(req).await,
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert("x-content-type-options", "nosniff".parse().unwrap());
    h.insert("x-frame-options", "DENY".parse().unwrap());
    h.insert("referrer-policy", "no-referrer".parse().unwrap());
    if noindex {
        h.insert(
            "x-robots-tag",
            "noindex, nofollow, noarchive".parse().unwrap(),
        );
    }
    res
}
async fn health(State(s): State<App>, OriginalUri(uri): OriginalUri) -> Outcome<Response> {
    tokio::time::timeout(
        Duration::from_secs(2),
        s.call(|st| Ok(st.db.query_row("SELECT 1", [], |_| Ok(()))?)),
    )
    .await
    .map_err(|_| Error::Unavailable)?
    .map_err(|_| Error::Unavailable)?;
    Ok(if uri.path() == "/healthz" {
        StatusCode::NO_CONTENT.into_response()
    } else {
        Json(json!({"status":"ok"})).into_response()
    })
}
async fn status(State(s): State<App>) -> Outcome<Json<Value>> {
    let enabled = s
        .call(|st| {
            let enc: Option<String> = st
                .db
                .query_row("SELECT value FROM settings WHERE key='mail'", [], |r| {
                    r.get(0)
                })
                .optional()?;
            let Some(enc) = enc else {
                return Ok(false);
            };
            let val = credentials::open(&st.key, &enc).map_err(|_| Error::Internal)?;
            Ok(
                serde_json::from_slice::<Value>(&val).map_err(|_| Error::Internal)?["enabled"]
                    .as_bool()
                    .unwrap_or(false),
            )
        })
        .await?;
    Ok(Json(
        json!({"mail_enabled":enabled,"version":option_env!("AUTH_BUILD_VERSION").unwrap_or("dev"),"schema_version":SCHEMA_VERSION}),
    ))
}
fn string(h: &HeaderMap, k: &str) -> String {
    h.get(k)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .into()
}
fn console_cookie(h: &HeaderMap) -> Option<String> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| c.trim().strip_prefix("auth_session="))
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
}
async fn login(
    State(s): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    OriginalUri(uri): OriginalUri,
    h: HeaderMap,
    body: std::result::Result<Json<Login>, JsonRejection>,
) -> Outcome<Response> {
    let Json(input) = body.map_err(|_| Error::Invalid)?;
    let api = uri
        .path()
        .starts_with("/v1/")
        .then(|| string(&h, "x-api-key"));
    let dummy = s.dummy.clone();
    let (v, raw) = s
        .call(move |st| {
            accounts::login(
                st,
                input,
                api,
                peer.ip().to_string(),
                string(&h, "user-agent"),
                &dummy,
            )
        })
        .await?;
    let mut res = Json(v).into_response();
    if let Some(raw) = raw {
        res.headers_mut().insert(
            header::SET_COOKIE,
            s.cookie(&raw, 604800)
                .parse()
                .map_err(|_| Error::Internal)?,
        );
    }
    Ok(res)
}
fn bearer(h: &HeaderMap) -> Option<String> {
    string(h, "authorization")
        .strip_prefix("Bearer ")
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}
async fn session(
    State(s): State<App>,
    OriginalUri(uri): OriginalUri,
    h: HeaderMap,
) -> Outcome<Response> {
    let api = uri
        .path()
        .starts_with("/v1/")
        .then(|| string(&h, "x-api-key"));
    let token = if api.is_some() {
        bearer(&h)
    } else {
        console_cookie(&h)
    }
    .filter(|t| !t.is_empty())
    .ok_or(Error::Unauthorized("请先登录"))?;
    let logout = uri.path().ends_with("/logout");
    let clear = logout && api.is_none();
    let action = if logout {
        SessionAction::Logout
    } else if uri.path().ends_with("/heartbeat") {
        SessionAction::Heartbeat
    } else {
        SessionAction::Read
    };
    let mut res = Json(
        s.call(move |st| accounts::use_session(st, api, token, action))
            .await?,
    )
    .into_response();
    if clear {
        res.headers_mut().insert(
            header::SET_COOKIE,
            s.cookie("", 0).parse().map_err(|_| Error::Internal)?,
        );
    }
    Ok(res)
}
