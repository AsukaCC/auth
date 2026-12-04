use super::*;
use axum::{extract::Path, routing::delete};
use rusqlite::{Transaction, params};
use serde::Deserialize;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/applications", get(list_apps).post(create_app))
        .route("/api/keys", get(list_keys).post(create_key))
        .route("/api/keys/{id}", delete(revoke))
        .route("/v1/auth/register", post(register))
}

pub(super) struct Owner {
    pub(super) uid: String,
    admin: bool,
}
pub(super) async fn managed<T: Send + 'static>(
    s: App,
    h: HeaderMap,
    f: impl FnOnce(&Transaction<'_>, Owner) -> Outcome<T> + Send + 'static,
) -> Outcome<T> {
    let raw = console_cookie(&h).ok_or(Error::Unauthorized("请先登录"))?;
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let (_, uid) = accounts::session(&tx, &raw, "console")?;
        let role: String =
            tx.query_row("SELECT role FROM users WHERE id=?", [&uid], |r| r.get(0))?;
        if !matches!(role.as_str(), "admin" | "developer") {
            return Err(Error::Forbidden("需要开发者或管理员权限"));
        }
        let v = f(
            &tx,
            Owner {
                uid,
                admin: role == "admin",
            },
        )?;
        tx.commit()?;
        Ok(v)
    })
    .await
}
pub(super) fn check_owner(tx: &Transaction, owner: &Owner, app: &str) -> Outcome<()> {
    if tx
        .prepare("SELECT 1 FROM applications WHERE id=? AND (? OR owner_id=?)")?
        .exists(params![app, owner.admin, owner.uid])?
    {
        Ok(())
    } else {
        Err(Error::Forbidden("没有此应用的管理权限"))
    }
}
pub(super) fn audit(
    tx: &Transaction,
    uid: &str,
    action: &str,
    detail: &str,
    peer: &SocketAddr,
) -> Outcome<()> {
    tx.execute(
        "INSERT INTO audit VALUES(?,?,?,?,?,unixepoch())",
        params![
            credentials::id(),
            uid,
            action,
            detail,
            peer.ip().to_string()
        ],
    )?;
    Ok(())
}
fn name_ok(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 80
}

async fn list_apps(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Value>> {
    managed(s,h,|tx,owner|{let mut q=tx.prepare("SELECT a.id,a.name,a.description,a.owner_id,a.created_at,(SELECT COUNT(*) FROM api_keys k WHERE k.app_id=a.id AND k.revoked=0) FROM applications a WHERE ? OR a.owner_id=? ORDER BY a.created_at DESC")?;
        let list=q.query_map(params![owner.admin,owner.uid],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"description":r.get::<_,String>(2)?,"owner_id":r.get::<_,String>(3)?,"created_at":r.get::<_,i64>(4)?,"key_count":r.get::<_,i64>(5)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(list))) }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewApp {
    name: String,
    #[serde(default)]
    description: String,
}
async fn create_app(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    body: std::result::Result<Json<NewApp>, JsonRejection>,
) -> Outcome<(StatusCode, Json<Value>)> {
    let Json(i) = body.map_err(|_| Error::Invalid)?;
    managed(s, h, move |tx, owner| {
        if !owner.admin {
            return Err(Error::Forbidden("仅管理员可以创建应用"));
        }
        if !name_ok(&i.name) || i.description.len() > 500 {
            return Err(Error::BadRequest("应用名称必填，描述最多 500 字节"));
        }
        let id = credentials::id();
        tx.execute(
            "INSERT INTO applications VALUES(?,?,?,?,unixepoch())",
            params![id, i.name, i.description, owner.uid],
        )?;
        audit(tx, &owner.uid, "application.create", &i.name, &ip)?;
        Ok((StatusCode::CREATED, Json(json!({"id":id}))))
    })
    .await
}
async fn list_keys(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Value>> {
    managed(s,h,|tx,owner|{let mut q=tx.prepare("SELECT k.id,k.app_id,a.name,k.name,k.prefix,k.scopes,k.created_at,k.last_used,k.revoked FROM api_keys k JOIN applications a ON k.app_id=a.id WHERE ? OR a.owner_id=? ORDER BY k.created_at DESC")?;
        let list=q.query_map(params![owner.admin,owner.uid],|r|Ok(json!({"id":r.get::<_,String>(0)?,"app_id":r.get::<_,String>(1)?,"app_name":r.get::<_,String>(2)?,"name":r.get::<_,String>(3)?,"prefix":r.get::<_,String>(4)?,"scopes":r.get::<_,String>(5)?.split(',').collect::<Vec<_>>(),"created_at":r.get::<_,i64>(6)?,"last_used":r.get::<_,i64>(7)?,"revoked":r.get::<_,bool>(8)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(list))) }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewKey {
    app_id: String,
    name: String,
    scopes: Vec<String>,
}
async fn create_key(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    body: std::result::Result<Json<NewKey>, JsonRejection>,
) -> Outcome<(StatusCode, Json<Value>)> {
    let Json(i) = body.map_err(|_| Error::Invalid)?;
    managed(s,h,move|tx,owner|{check_owner(tx,&owner,&i.app_id)?;
        if !name_ok(&i.name)||i.scopes.is_empty(){return Err(Error::BadRequest("请填写密钥名称并选择权限"));}
        if i.scopes.contains(&"permissions:manage".to_owned()) && !owner.admin {return Err(Error::Forbidden("仅管理员可以签发权限管理 Key"));}
        if i.scopes.iter().enumerate().any(|(n,k)|!matches!(k.as_str(),"auth:register"|"auth:login"|"session:read"|"permissions:check"|"permissions:manage")||i.scopes[..n].contains(k)){return Err(Error::BadRequest("权限范围无效或重复"));}
        let raw=format!("ak_{}",credentials::token());let id=credentials::id();tx.execute("INSERT INTO api_keys(id,app_id,name,prefix,hash,scopes,created_at) VALUES(?,?,?,?,?,?,unixepoch())",params![id,i.app_id,i.name,&raw[..11],credentials::digest(&raw),i.scopes.join(",")])?;audit(tx,&owner.uid,"key.create",&format!("{} {}",i.app_id,i.name),&ip)?;Ok((StatusCode::CREATED,Json(json!({"id":id,"key":raw}))))}).await
}
async fn revoke(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    h: HeaderMap,
) -> Outcome<Json<Value>> {
    managed(s, h, move |tx, owner| {
        let app: String = tx
            .query_row("SELECT app_id FROM api_keys WHERE id=?", [&id], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or(Error::NotFound("密钥不存在"))?;
        check_owner(tx, &owner, &app)?;
        tx.execute("UPDATE api_keys SET revoked=1 WHERE id=?", [&id])?;
        audit(tx, &owner.uid, "key.revoke", &id, &ip)?;
        Ok(Json(json!({"ok":true})))
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    email: String,
    name: String,
    password: String,
}
async fn register(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    body: std::result::Result<Json<Registration>, JsonRejection>,
) -> Outcome<(StatusCode, Json<Value>)> {
    let Json(i) = body.map_err(|_| Error::Invalid)?;
    let key = string(&h, "x-api-key");
    s.call(move|st|{
        let tx=st.db.transaction()?;let app=accounts::app_for_key(&tx,&key,"auth:register")?;let email=i.email.trim().to_lowercase();
        if !email_address::EmailAddress::is_valid(&email)||email.len()>254||email.contains(['<','>'])||!name_ok(&i.name){return Err(Error::BadRequest("邮箱或姓名不正确"));}
        if !(10..=72).contains(&i.password.len()){return Err(Error::BadRequest("密码需要 10–72 个字节"));}
        let hash=credentials::password_hash(&i.password).map_err(|_|Error::Internal)?;let uid=credentials::id();
        if tx.execute("INSERT INTO users(id,email,name,password,role,created_at) VALUES(?,?,?,?,'user',unixepoch()) ON CONFLICT(email) DO NOTHING",params![uid,email,i.name,hash])?!=1{return Err(Error::Conflict("此邮箱无法注册"));}
        audit(&tx,&uid,"auth.register",&app,&ip)?;let u=accounts::user(&tx,&uid)?;tx.commit()?;Ok((StatusCode::CREATED,Json(json!({"user":u})))) }).await
}
