use super::{
    applications::{check_owner, managed},
    security::{Body, audit, console, ok, reauth},
    *,
};
use axum::{extract::Path, routing::put};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;
mod browser;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .merge(browser::routes())
        .route("/v1/auth/oauth/exchange", post(exchange))
        .route("/api/auth/oauth/providers", get(public))
        .route("/api/admin/oauth", get(admin))
        .route("/api/admin/oauth/{provider}", put(save))
        .route("/api/account/identities", get(identities))
        .route("/api/account/identities/{provider}/unlink", post(unlink))
        .route(
            "/api/applications/{id}/oauth",
            get(get_redirects).put(set_redirects),
        )
}
type Reply = Outcome<Json<Value>>;
const PROVIDERS: [&str; 2] = ["google", "github"];

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Flow {
    intent: String,
    config_hash: String,
    user_id: String,
    security: String,
    subject: String,
    app_id: String,
    key_hash: String,
    redirect_uri: String,
    challenge: String,
    client_state: String,
    session_id: String,
    verifier: String,
    email: String,
    name: String,
}
fn invalid() -> Error {
    Error::Unauthorized("授权已失效，请重新开始")
}
fn flow(db: &Connection, k: &[u8; 32], raw: &str, phase: &str) -> Outcome<(String, String, Flow)> {
    let(p,browser,enc):(String,String,String)=db.query_row("SELECT provider,browser_hash,payload FROM oauth_flows WHERE hash=? AND phase=? AND expires_at>unixepoch() AND attempts<5",params![credentials::digest(raw),phase],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.ok_or_else(invalid)?;
    let f = serde_json::from_slice(&credentials::open(k, &enc).map_err(|_| Error::Internal)?)
        .map_err(|_| Error::Internal)?;
    Ok((p, browser, f))
}
fn fingerprint(c: &Config) -> Outcome<String> {
    let bytes = serde_json::to_string(c)
        .map_err(|_| Error::Internal)?
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    Ok(credentials::digest(&bytes))
}
fn security_hash(db: &Connection, uid: &str) -> Outcome<String> {
    let snapshot:String=db.query_row("SELECT password||':'||totp||':'||coalesce((SELECT group_concat(binding_id,',') FROM (SELECT binding_id FROM oauth_identities WHERE user_id=?1 ORDER BY provider)),'') FROM users WHERE id=?1 AND disabled=0",[uid],|r|r.get(0)).optional()?.ok_or_else(invalid)?;
    Ok(credentials::digest(&snapshot))
}
fn app_allowed(db: &Connection, f: &Flow, register: bool) -> Outcome<()> {
    if !f.app_id.is_empty() {
        let scopes:String=db.query_row("SELECT k.scopes FROM api_keys k JOIN applications a ON a.id=k.app_id JOIN users u ON u.id=a.owner_id WHERE k.hash=? AND a.id=? AND k.revoked=0 AND u.disabled=0 AND u.role IN ('developer','admin')",params![f.key_hash,f.app_id],|r|r.get(0)).optional()?.ok_or_else(invalid)?;
        if !scopes.split(',').any(|s| s == "auth:login")
            || register && !scopes.split(',').any(|s| s == "auth:register")
            || !redirects(db, &f.app_id)?.contains(&f.redirect_uri)
        {
            return Err(invalid());
        }
    }
    Ok(())
}
fn check_flow(db: &Connection, k: &[u8; 32], p: &str, f: &Flow) -> Outcome<Config> {
    let c = config(db, k, p)?;
    if !c.enabled || fingerprint(&c)? != f.config_hash {
        return Err(invalid());
    }
    app_allowed(db, f, false)?;
    Ok(c)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    code: String,
    code_verifier: String,
    redirect_uri: String,
}
async fn exchange(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Exchange>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let key = string(&h, "x-api-key");
        let aid = accounts::app_for_key(&tx, &key, "auth:login")?;
        let (p, _, f) = flow(&tx, &st.key, &i.code, "grant")?;
        if f.intent != "login"
            || aid != f.app_id
            || f.key_hash != credentials::digest(&key)
            || f.redirect_uri != i.redirect_uri
            || !(43..=128).contains(&i.code_verifier.len())
            || !i
                .code_verifier
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._~-".contains(&c))
            || credentials::challenge(&i.code_verifier) != f.challenge
        {
            return Err(invalid());
        }
        check_flow(&tx, &st.key, &p, &f)?;
        if security_hash(&tx, &f.user_id)? != f.security
            || !tx
                .prepare(
                    "SELECT 1 FROM oauth_identities WHERE provider=? AND subject=? AND user_id=?",
                )?
                .exists(params![p, f.subject, f.user_id])?
        {
            return Err(invalid());
        }
        if tx.execute(
            "DELETE FROM oauth_flows WHERE hash=? AND phase='grant' AND expires_at>unixepoch()",
            [credentials::digest(&i.code)],
        )? != 1
        {
            return Err(invalid());
        }
        let (out, _) = accounts::mint(
            &tx,
            &f.user_id,
            &aid,
            &ip.ip().to_string(),
            &string(&h, "user-agent"),
            security::now(&tx)?,
        )?;
        tx.commit()?;
        Ok(Json(out))
    })
    .await
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Config {
    enabled: bool,
    client_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    client_secret: String,
    allow_signup: bool,
    revision: String,
}
fn config(db: &Connection, k: &[u8; 32], p: &str) -> Outcome<Config> {
    if !PROVIDERS.contains(&p) {
        return Err(Error::NotFound("不支持的登录服务"));
    }
    let raw: Option<String> = db
        .query_row(
            "SELECT value FROM settings WHERE key=?",
            [format!("oauth.{p}")],
            |r| r.get(0),
        )
        .optional()?;
    match raw {
        None => Ok(Config::default()),
        Some(v) => serde_json::from_slice(&credentials::open(k, &v).map_err(|_| Error::Internal)?)
            .map_err(|_| Error::Internal),
    }
}
async fn public(State(s): State<App>) -> Reply {
    s.call(|st| {
        let mut list = vec![];
        for p in PROVIDERS {
            let c = config(&st.db, &st.key, p)?;
            if c.enabled {
                list.push(json!({"provider":p,"allow_signup":c.allow_signup}))
            }
        }
        Ok(Json(json!({"providers":list})))
    })
    .await
}
async fn admin(State(s): State<App>, h: HeaderMap) -> Reply {
    let origin = s.origin.clone();
    console(s,h,true,move|tx,_,k|{let mut list=vec![];for p in PROVIDERS{let c=config(tx,k,p)?;list.push(json!({"provider":p,"allow_signup":c.allow_signup,"enabled":c.enabled,"client_id":c.client_id,"has_secret":!c.client_secret.is_empty(),"revision":c.revision,"callback_url":format!("{origin}/api/auth/oauth/{p}/callback")}))}Ok(Json(json!({"providers":list})))}).await
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Edit {
    enabled: bool,
    client_id: String,
    client_secret: String,
    allow_signup: bool,
    expected_revision: String,
    password: String,
    code: String,
}
async fn save(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(p): Path<String>,
    h: HeaderMap,
    b: Body<Edit>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, true, move |tx, a, k| {
        let old = config(tx, k, &p)?;
        reauth(tx, k, &a.uid, &i.password, &i.code)?;
        if old.revision != i.expected_revision {
            return Err(Error::Conflict("配置已变更，请刷新后重试"));
        }
        let client_id = i.client_id.trim();
        if client_id.len() > 500
            || i.client_secret.len() > 2000
            || client_id.contains(['\n', '\r', '\0'])
            || i.client_secret.contains(['\n', '\r', '\0'])
        {
            return Err(Error::Invalid);
        }
        if !old.client_id.is_empty()
            && client_id != old.client_id
            && (i.client_secret.is_empty() || i.client_secret == old.client_secret)
        {
            return Err(Error::BadRequest(
                "变更 Client ID 时请同时填写新的 Client Secret",
            ));
        }
        let secret = if i.client_secret.is_empty() {
            old.client_secret
        } else {
            i.client_secret
        };
        if i.enabled && (client_id.is_empty() || secret.is_empty()) {
            return Err(Error::BadRequest("启用前请填写 Client ID 和 Client Secret"));
        }
        let c = Config {
            enabled: i.enabled,
            client_id: client_id.into(),
            client_secret: secret,
            allow_signup: i.allow_signup,
            revision: credentials::token(),
        };
        let sealed = credentials::seal(k, &serde_json::to_vec(&c).map_err(|_| Error::Internal)?)
            .map_err(|_| Error::Internal)?;
        tx.execute(
            "INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![format!("oauth.{p}"), sealed],
        )?;
        audit(tx, &a.uid, "oauth.configure", &p, ip)?;
        Ok(ok())
    })
    .await
}
async fn identities(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s,h,false,|tx,a,_|{let mut q=tx.prepare("SELECT provider,email,created_at FROM oauth_identities WHERE user_id=? ORDER BY provider")?;let vals=q.query_map([a.uid],|r|Ok(json!({"provider":r.get::<_,String>(0)?,"email":r.get::<_,String>(1)?,"created_at":r.get::<_,i64>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(json!({"identities":vals})))}).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    password: String,
    #[serde(default)]
    code: String,
}
async fn unlink(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(p): Path<String>,
    h: HeaderMap,
    b: Body<Proof>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, false, move |tx, a, k| {
        reauth(tx, k, &a.uid, &i.password, &i.code)?;
        if tx.execute(
            "DELETE FROM oauth_identities WHERE user_id=? AND provider=?",
            params![a.uid, p],
        )? != 1
        {
            return Err(Error::NotFound("未绑定此服务"));
        }
        tx.execute(
            "DELETE FROM sessions WHERE user_id=? AND id<>?",
            params![a.uid, a.sid],
        )?;
        audit(tx, &a.uid, "oauth.unbind", &p, ip)?;
        Ok(ok())
    })
    .await
}
fn redirects(db: &Connection, aid: &str) -> Outcome<Vec<String>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT redirect_uris FROM application_oauth WHERE app_id=?",
            [aid],
            |r| r.get(0),
        )
        .optional()?;
    serde_json::from_str(raw.as_deref().unwrap_or("[]")).map_err(|_| Error::Internal)
}
fn valid_redirect(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw) else { return false };
    raw.trim() == raw
        && raw.len() <= 2000
        && !raw.chars().any(char::is_control)
        && !raw.contains('\\')
        && u.username().is_empty()
        && u.password().is_none()
        && u.fragment().is_none()
        && u.host_str().is_some_and(|s| !s.contains('*'))
        && (u.scheme() == "https"
            || u.scheme() == "http"
                && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
        && !u
            .query_pairs()
            .any(|(k, _)| matches!(k.as_ref(), "code" | "state" | "error"))
}
async fn get_redirects(State(s): State<App>, Path(id): Path<String>, h: HeaderMap) -> Reply {
    managed(s, h, move |tx, a| {
        check_owner(tx, &a, &id)?;
        Ok(Json(json!({"redirect_uris":redirects(tx,&id)?})))
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Redirects {
    redirect_uris: Vec<String>,
}
async fn set_redirects(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    h: HeaderMap,
    b: Body<Redirects>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    managed(s,h,move|tx,a|{check_owner(tx,&a,&id)?;let mut seen=HashSet::new();if i.redirect_uris.len()>10 || i.redirect_uris.iter().any(|u|!valid_redirect(u)||!seen.insert(u)){return Err(Error::BadRequest("回调地址必须为精确 HTTPS 地址且不能重复，本机开发允许 HTTP"))}tx.execute("INSERT INTO application_oauth VALUES(?,?) ON CONFLICT(app_id) DO UPDATE SET redirect_uris=excluded.redirect_uris",params![id,json!(i.redirect_uris).to_string()])?;audit(tx,&a.uid,"oauth.redirects",&id,ip)?;Ok(ok())}).await
}
