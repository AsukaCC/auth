use super::*;
use axum::{
    extract::Path,
    routing::{delete, patch},
};
use rusqlite::{Transaction, params};
use serde::Deserialize;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/sessions", get(sessions))
        .route("/api/sessions/{id}", delete(revoke))
        .route("/api/password", post(password))
        .route("/api/2fa/setup", post(setup))
        .route("/api/2fa/enable", post(enable))
        .route("/api/2fa/disable", post(disable))
        .route("/api/audit", get(audits))
        .route("/api/admin/users", get(users))
        .route("/api/admin/users/{id}", patch(update_user))
}

pub(super) struct Actor {
    pub uid: String,
    pub sid: String,
    pub admin: bool,
}
pub(super) async fn console<T: Send + 'static>(
    s: App,
    h: HeaderMap,
    admin: bool,
    f: impl FnOnce(&Transaction<'_>, Actor, &[u8; 32]) -> Outcome<T> + Send + 'static,
) -> Outcome<T> {
    let raw = console_cookie(&h).ok_or(Error::Unauthorized("请先登录"))?;
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let (sid, uid) = accounts::session(&tx, &raw, "console")?;
        let is_admin: bool =
            tx.query_row("SELECT role='admin' FROM users WHERE id=?", [&uid], |r| {
                r.get(0)
            })?;
        if admin && !is_admin {
            return Err(Error::Forbidden("需要管理员权限"));
        }
        let result = f(
            &tx,
            Actor {
                sid,
                uid,
                admin: is_admin,
            },
            &st.key,
        )?;
        tx.commit()?;
        Ok(result)
    })
    .await
}
pub(super) fn audit(
    tx: &Transaction,
    uid: &str,
    kind: &str,
    detail: &str,
    ip: SocketAddr,
) -> Outcome<()> {
    tx.execute(
        "INSERT INTO audit VALUES(?,?,?,?,?,unixepoch())",
        params![credentials::id(), uid, kind, detail, ip.ip().to_string()],
    )?;
    Ok(())
}
type Reply = Outcome<Json<Value>>;
pub(super) type Body<T> = std::result::Result<Json<T>, JsonRejection>;
pub(super) fn ok() -> Json<Value> {
    Json(json!({"ok":true}))
}
pub(super) fn now(tx: &Transaction) -> Outcome<i64> {
    Ok(tx.query_row("SELECT unixepoch()", [], |r| r.get(0))?)
}
pub(super) fn check_password(tx: &Transaction, uid: &str, raw: &str) -> Outcome<()> {
    let stored: String =
        tx.query_row("SELECT password FROM users WHERE id=?", [uid], |r| r.get(0))?;
    if !credentials::password_matches(raw, &stored) {
        return Err(Error::Forbidden("当前密码不正确"));
    }
    Ok(())
}
pub(super) fn new_password(raw: &str) -> Outcome<String> {
    if !(10..=72).contains(&raw.len()) {
        return Err(Error::BadRequest("密码需要 10–72 个字节"));
    }
    credentials::password_hash(raw).map_err(|_| Error::Internal)
}
fn factor(tx: &Transaction, uid: &str) -> Outcome<String> {
    Ok(tx.query_row("SELECT totp FROM users WHERE id=?", [uid], |r| r.get(0))?)
}
pub(super) fn reauth(
    tx: &Transaction,
    key: &[u8; 32],
    uid: &str,
    password: &str,
    code: &str,
) -> Outcome<()> {
    check_password(tx, uid, password)?;
    let enc = factor(tx, uid)?;
    if !enc.is_empty() {
        accounts::verify_code(tx, key, uid, &enc, code.trim(), now(tx)?)
            .map_err(|_| Error::Forbidden("请输入有效的两步验证码"))?;
    }
    Ok(())
}
fn revoke_others(tx: &Transaction, a: &Actor) -> Outcome<()> {
    tx.execute(
        "DELETE FROM sessions WHERE user_id=? AND id<>?",
        params![a.uid, a.sid],
    )?;
    Ok(())
}
pub(super) fn clear_factors(tx: &Transaction, uid: &str) -> Outcome<()> {
    tx.execute(
        "UPDATE users SET totp='',pending_totp='',last_totp=0 WHERE id=?",
        [uid],
    )?;
    tx.execute("DELETE FROM backup_codes WHERE user_id=?", [uid])?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    current_password: String,
    password: String,
    #[serde(default)]
    code: String,
}
async fn password(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Change>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, false, move |tx, a, k| {
        reauth(tx, k, &a.uid, &i.current_password, &i.code)?;
        let hash = new_password(&i.password)?;
        tx.execute(
            "UPDATE users SET password=? WHERE id=?",
            params![hash, a.uid],
        )?;
        revoke_others(tx, &a)?;
        tx.execute("DELETE FROM recovery WHERE user_id=?", [&a.uid])?;
        audit(tx, &a.uid, "password.change", "", ip)?;
        Ok(ok())
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Password {
    password: String,
}
async fn setup(State(s): State<App>, h: HeaderMap, b: Body<Password>) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, false, move |tx, a, k| {
        if !factor(tx, &a.uid)?.is_empty() {
            return Err(Error::Conflict("已启用两步验证"));
        }
        check_password(tx, &a.uid, &i.password)?;
        let email: String =
            tx.query_row("SELECT email FROM users WHERE id=?", [&a.uid], |r| r.get(0))?;
        let secret = credentials::totp_secret();
        let sealed = credentials::seal(k, secret.as_bytes()).map_err(|_| Error::Internal)?;
        tx.execute(
            "UPDATE users SET pending_totp=? WHERE id=?",
            params![sealed, a.uid],
        )?;
        let mut uri = url::Url::parse("otpauth://totp/").map_err(|_| Error::Internal)?;
        uri.path_segments_mut()
            .map_err(|_| Error::Internal)?
            .pop_if_empty()
            .push(&format!("Auth Center:{email}"));
        uri.query_pairs_mut()
            .append_pair("issuer", "Auth Center")
            .append_pair("secret", &secret);
        Ok(Json(json!({"secret":secret,"url":uri.as_str()})))
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    code: String,
}
async fn enable(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Code>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s,h,false,move|tx,a,k|{
 let enc:String=tx.query_row("SELECT pending_totp FROM users WHERE id=?",[&a.uid],|r|r.get(0))?;let step=accounts::matched_totp(k,&enc,&i.code,now(tx)?)?.ok_or(Error::BadRequest("验证码不正确，请重新检查验证器"))?;
 if tx.execute("UPDATE users SET totp=pending_totp,pending_totp='',last_totp=? WHERE id=? AND totp='' AND pending_totp=?",params![step,a.uid,enc])?!=1{return Err(Error::Conflict("配置已变更，请重新开始"))}
 let mut codes=Vec::new();for _ in 0..8{let c=credentials::token()[..12].to_owned();tx.execute("INSERT INTO backup_codes VALUES(?,?)",params![a.uid,credentials::digest(&c)])?;codes.push(c)}revoke_others(tx,&a)?;audit(tx,&a.uid,"2fa.enable","",ip)?;Ok(Json(json!({"backup_codes":codes})))}).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Both {
    password: String,
    code: String,
}
async fn disable(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Both>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, false, move |tx, a, k| {
        if factor(tx, &a.uid)?.is_empty() {
            return Err(Error::Forbidden("未启用两步验证"));
        }
        reauth(tx, k, &a.uid, &i.password, &i.code)?;
        clear_factors(tx, &a.uid)?;
        audit(tx, &a.uid, "2fa.disable", "", ip)?;
        Ok(ok())
    })
    .await
}
async fn sessions(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s,h,false,|tx,a,_|{let mut q=tx.prepare("SELECT s.id,s.app_id,COALESCE(app.name,'Auth 控制台'),s.ip,s.agent,s.last_seen,s.created_at,s.expires_at,unixepoch()-s.last_seen<120,s.id=? FROM sessions s LEFT JOIN applications app ON s.app_id=app.id WHERE s.user_id=? AND s.expires_at>unixepoch() ORDER BY s.last_seen DESC")?;let rows=q.query_map(params![a.sid,a.uid],|r|Ok(json!({"id":r.get::<_,String>(0)?,"app_id":r.get::<_,String>(1)?,"app_name":r.get::<_,String>(2)?,"ip":r.get::<_,String>(3)?,"agent":r.get::<_,String>(4)?,"last_seen":r.get::<_,i64>(5)?,"created_at":r.get::<_,i64>(6)?,"expires_at":r.get::<_,i64>(7)?,"online":r.get::<_,bool>(8)?,"current":r.get::<_,bool>(9)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(rows)))}).await
}
async fn revoke(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    h: HeaderMap,
) -> Reply {
    console(s, h, false, move |tx, a, _| {
        if tx.execute(
            "DELETE FROM sessions WHERE id=? AND user_id=?",
            params![id, a.uid],
        )? != 1
        {
            return Err(Error::NotFound("会话不存在"));
        }
        audit(tx, &a.uid, "session.revoke", &id, ip)?;
        Ok(ok())
    })
    .await
}
async fn audits(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s,h,false,|tx,a,_|{let mut q=tx.prepare("SELECT a.action,a.detail,a.ip,a.created_at,COALESCE(u.email,'system') FROM audit a LEFT JOIN users u ON u.id=a.user_id WHERE ? OR a.user_id=? ORDER BY a.created_at DESC LIMIT 100")?;let rows=q.query_map(params![a.admin,a.uid],|r|Ok(json!({"action":r.get::<_,String>(0)?,"detail":r.get::<_,String>(1)?,"ip":r.get::<_,String>(2)?,"created_at":r.get::<_,i64>(3)?,"email":r.get::<_,String>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(rows)))}).await
}
async fn users(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s,h,true,|tx,_,_|{let mut q=tx.prepare("SELECT id,email,name,role,disabled,totp<>'',created_at FROM users ORDER BY created_at DESC")?;let list=q.query_map([],accounts::user_row)?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(list)))}).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    role: String,
    disabled: bool,
}
async fn update_user(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    h: HeaderMap,
    b: Body<Update>,
) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    console(s, h, true, move |tx, a, _| {
        if !matches!(i.role.as_str(), "admin" | "developer" | "user") {
            return Err(Error::BadRequest("角色无效"));
        }
        if id == a.uid && (i.role != "admin" || i.disabled) {
            return Err(Error::BadRequest("不能降级或停用自己的管理员账户"));
        }
        if tx.execute(
            "UPDATE users SET role=?,disabled=? WHERE id=?",
            params![i.role, i.disabled, id],
        )? != 1
        {
            return Err(Error::NotFound("用户不存在"));
        }
        if i.disabled {
            tx.execute("DELETE FROM sessions WHERE user_id=?", [&id])?;
        }
        audit(tx, &a.uid, "user.update", &format!("{} {}", id, i.role), ip)?;
        Ok(ok())
    })
    .await
}
