use super::*;
use axum::extract::{Path, Query};
use rusqlite::Transaction;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[cfg(test)]
mod tests;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/applications/{id}/permissions", get(read).put(save))
        .route("/api/applications/{id}/members", get(members))
        .route(
            "/api/applications/{id}/members/{uid}/roles",
            get(member).put(assign),
        )
        .route("/v1/applications/{id}/permissions", get(read).put(save))
        .route("/v1/applications/{id}/members", get(members))
        .route(
            "/v1/applications/{id}/members/{uid}/roles",
            get(member).put(assign),
        )
        .route("/v1/permissions/{permission}", get(check))
        .route("/v1/session/permissions", get(effective))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    permission: String,
    roles: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Policy {
    revision: u64,
    #[serde(default)]
    custom_roles: Vec<String>,
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    expected_revision: u64,
    custom_roles: Option<Vec<String>>,
    rules: Vec<Rule>,
}

fn valid_permission(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

fn read_setting<T: Default + DeserializeOwned>(tx: &Transaction, key: &str) -> Outcome<T> {
    let stored: Option<String> = tx
        .query_row("SELECT value FROM settings WHERE key=?", [key], |r| {
            r.get(0)
        })
        .optional()?;
    match stored {
        Some(value) => serde_json::from_str(&value).map_err(|_| Error::Internal),
        None => Ok(T::default()),
    }
}

fn load(tx: &Transaction, app: &str) -> Outcome<Policy> {
    read_setting(tx, &format!("permissions.{app}"))
}

fn store_setting(tx: &Transaction, key: &str, value: &impl Serialize) -> Outcome<()> {
    let encoded = serde_json::to_string(value).map_err(|_| Error::Internal)?;
    tx.execute("INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [key, &encoded])?;
    Ok(())
}

async fn manage<T: Send + 'static>(
    s: App,
    uri: OriginalUri,
    h: HeaderMap,
    app: String,
    operation: impl FnOnce(&Transaction, &str, &str) -> Outcome<T> + Send + 'static,
) -> Outcome<T> {
    if uri.0.path().starts_with("/api/") {
        return security::console(s, h, true, move |tx, actor, _| {
            if !tx
                .prepare("SELECT 1 FROM applications WHERE id=?")?
                .exists([&app])?
            {
                return Err(Error::NotFound("应用不存在"));
            }
            operation(tx, &app, &actor.uid)
        })
        .await;
    }
    let token = bearer(&h).ok_or(Error::Unauthorized("缺少管理员应用会话"))?;
    let key = string(&h, "x-api-key");
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let bound = accounts::app_for_key(&tx, &key, "permissions:manage")?;
        if bound != app {
            return Err(Error::Forbidden("Key 不属于此应用"));
        }
        let (_, uid) = accounts::session(&tx, &token, &app)?;
        if platform_role(&tx, &uid)? != "admin" {
            return Err(Error::Forbidden("需要管理员权限"));
        }
        let result = operation(&tx, &app, &uid)?;
        tx.commit()?;
        Ok(result)
    })
    .await
}

fn platform_role(tx: &Transaction, uid: &str) -> Outcome<String> {
    tx.query_row("SELECT role FROM users WHERE id=?", [uid], |r| r.get(0))
        .optional()?
        .ok_or(Error::NotFound("用户不存在"))
}

async fn read(
    State(s): State<App>,
    Path(app): Path<String>,
    uri: OriginalUri,
    h: HeaderMap,
) -> Outcome<Json<Policy>> {
    manage(s, uri, h, app, |tx, app, _| Ok(Json(load(tx, app)?))).await
}

async fn save(
    State(s): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(app): Path<String>,
    uri: OriginalUri,
    h: HeaderMap,
    body: std::result::Result<Json<Update>, JsonRejection>,
) -> Outcome<Json<Policy>> {
    let Json(update) = body.map_err(|_| Error::Invalid)?;
    manage(s, uri, h, app, move |tx, app, actor| {
        let current = load(tx, app)?;
        if current.revision != update.expected_revision {
            return Err(Error::Conflict("权限规则已更新，请重新加载"));
        }
        if update.rules.len() > 128 {
            return Err(Error::BadRequest("每个应用最多配置 128 项权限"));
        }
        let roles = update
            .custom_roles
            .unwrap_or_else(|| current.custom_roles.clone());
        let mut unique = HashSet::new();
        if roles.len() > 64
            || roles
                .iter()
                .any(|r| !valid_permission(r) || builtin(r) || !unique.insert(r))
        {
            return Err(Error::BadRequest(
                "自定义角色标识无效、保留、重复或超过 64 个",
            ));
        }
        let mut names = HashSet::new();
        for rule in &update.rules {
            if !valid_permission(&rule.permission) || !names.insert(&rule.permission) {
                return Err(Error::BadRequest("权限标识格式无效或重复"));
            }
            if rule.roles.iter().enumerate().any(|(i, role)| {
                !(builtin(role) || roles.contains(role)) || rule.roles[..i].contains(role)
            }) {
                return Err(Error::BadRequest("请选择有效且不重复的角色"));
            }
        }
        if current.custom_roles.iter().any(|r| !roles.contains(r)) {
            prune_roles(tx, app, &roles)?;
        }
        let policy = Policy {
            revision: next_revision(current.revision)?,
            custom_roles: roles,
            rules: update.rules,
        };
        store_setting(tx, &format!("permissions.{app}"), &policy)?;
        applications::audit(tx, actor, "application.permissions", app, &peer)?;
        Ok(Json(policy))
    })
    .await
}

fn builtin(role: &str) -> bool {
    matches!(role, "admin" | "developer" | "user")
}
fn next_revision(n: u64) -> Outcome<u64> {
    n.checked_add(1).ok_or(Error::Internal)
}

#[derive(Default, Deserialize, Serialize)]
struct Membership {
    revision: u64,
    roles: Vec<String>,
}

fn membership_key(app: &str, uid: &str) -> String {
    format!("membership.{app}.{uid}")
}

#[derive(Deserialize)]
struct Page {
    page: Option<u32>,
}

async fn members(
    State(s): State<App>,
    Path(app): Path<String>,
    uri: OriginalUri,
    h: HeaderMap,
    Query(query): Query<Page>,
) -> Outcome<Json<Value>> {
    manage(s,uri,h,app,move |tx,app,_| {
        let page = query.page.unwrap_or(1);
        if page == 0 { return Err(Error::Invalid); }
        let prefix = membership_key(app,"");
        let mut stmt = tx.prepare("SELECT u.id,u.name,u.email FROM settings s JOIN users u ON u.id=substr(s.key,length(?1)+1)
            WHERE s.key >= ?1 AND s.key < ?2 AND json_array_length(s.value,'$.roles') > 0 ORDER BY s.key LIMIT 26 OFFSET ?3")?;
        let mut items = stmt.query_map(rusqlite::params![prefix,format!("membership.{app}/"),i64::from(page-1)*25],
            |r| Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"email":r.get::<_,String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = items.len() > 25;
        items.truncate(25);
        Ok(Json(json!({"items":items,"page":page,"has_more":has_more})))
    }).await
}

// Delete role assignments in the same transaction so recreating a role never restores old grants.
fn prune_roles(tx: &Transaction, app: &str, roles: &[String]) -> Outcome<()> {
    let mut query = tx.prepare("SELECT key,value FROM settings WHERE key >= ? AND key < ?")?;
    let rows = query
        .query_map(
            [membership_key(app, ""), format!("membership.{app}/")],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, data) in rows {
        let mut grants: Membership = serde_json::from_str(&data).map_err(|_| Error::Internal)?;
        let count = grants.roles.len();
        grants.roles.retain(|r| roles.contains(r));
        if grants.roles.len() != count {
            grants.revision = next_revision(grants.revision)?;
            store_setting(tx, &key, &grants)?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    expected_revision: u64,
    policy_revision: u64,
    roles: Vec<String>,
}

fn member_view(
    tx: &Transaction,
    app: &str,
    uid: &str,
    policy: &Policy,
    grants: &Membership,
) -> Outcome<Json<Value>> {
    let role = platform_role(tx, uid)?;
    let permissions: Vec<_> = policy
        .rules
        .iter()
        .filter(|r| allows(r, &role, grants))
        .map(|r| &r.permission)
        .collect();
    Ok(Json(
        json!({"user_id":uid,"platform_role":role,"roles":grants.roles,"revision":grants.revision,
        "policy_revision":policy.revision,"app_id":app,"permissions":permissions}),
    ))
}
fn allows(rule: &Rule, platform: &str, grants: &Membership) -> bool {
    platform == "admin"
        || rule
            .roles
            .iter()
            .any(|r| r == platform || grants.roles.contains(r))
}

async fn member(
    State(s): State<App>,
    Path((app, uid)): Path<(String, String)>,
    uri: OriginalUri,
    h: HeaderMap,
) -> Outcome<Json<Value>> {
    manage(s, uri, h, app, move |tx, app, _| {
        member_view(
            tx,
            app,
            &uid,
            &load(tx, app)?,
            &read_setting(tx, &membership_key(app, &uid))?,
        )
    })
    .await
}

async fn assign(
    State(s): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((app, uid)): Path<(String, String)>,
    uri: OriginalUri,
    h: HeaderMap,
    body: std::result::Result<Json<Assignment>, JsonRejection>,
) -> Outcome<Json<Value>> {
    let Json(update) = body.map_err(|_| Error::Invalid)?;
    manage(s, uri, h, app, move |tx, app, actor| {
        let policy = load(tx, app)?;
        let key = membership_key(app, &uid);
        let current: Membership = read_setting(tx, &key)?;
        if policy.revision != update.policy_revision || current.revision != update.expected_revision
        {
            return Err(Error::Conflict("授权已变更，请重新加载"));
        }
        let mut seen = HashSet::new();
        if update
            .roles
            .iter()
            .any(|role| !policy.custom_roles.contains(role) || !seen.insert(role))
        {
            return Err(Error::BadRequest(
                "只能分配本应用已定义且不重复的自定义角色",
            ));
        }
        let next = Membership {
            revision: next_revision(current.revision)?,
            roles: update.roles,
        };
        let view = member_view(tx, app, &uid, &policy, &next)?;
        store_setting(tx, &key, &next)?;
        applications::audit(
            tx,
            actor,
            "application.member_roles",
            &format!("{app}/{uid}"),
            &peer,
        )?;
        Ok(view)
    })
    .await
}

async fn effective(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Value>> {
    let token = bearer(&h).ok_or(Error::Unauthorized("缺少用户会话"))?;
    let key = string(&h, "x-api-key");
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let app = accounts::app_for_key(&tx, &key, "permissions:check")?;
        let (_, uid) = accounts::session(&tx, &token, &app)?;
        let view = member_view(
            &tx,
            &app,
            &uid,
            &load(&tx, &app)?,
            &read_setting(&tx, &membership_key(&app, &uid))?,
        )?;
        tx.commit()?;
        Ok(view)
    })
    .await
}

async fn check(
    State(s): State<App>,
    Path(permission): Path<String>,
    h: HeaderMap,
) -> Outcome<Json<Value>> {
    let token = bearer(&h).ok_or(Error::Unauthorized("缺少用户会话"))?;
    let key = string(&h, "x-api-key");
    s.call(move |st| {
        let tx = st.db.transaction()?;
        let app = accounts::app_for_key(&tx, &key, "permissions:check")?;
        let (_, uid) = accounts::session(&tx, &token, &app)?;
        if !valid_permission(&permission) {
            return Err(Error::BadRequest("权限标识格式无效"));
        }
        let role = platform_role(&tx, &uid)?;
        let grants = read_setting(&tx, &membership_key(&app, &uid))?;
        let policy = load(&tx, &app)?;
        if !policy
            .rules
            .iter()
            .any(|r| r.permission == permission && allows(r, &role, &grants))
        {
            return Err(Error::Forbidden("用户没有此应用权限"));
        }
        tx.commit()?;
        Ok(Json(
            json!({"allowed":true,"app_id":app,"user_id":uid,"permission":permission}),
        ))
    })
    .await
}
