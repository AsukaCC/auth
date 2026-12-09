use super::http::{Error, Outcome};
use auth_core::{
    Store,
    credentials::{digest, id, open, password_matches, token},
};
use hmac::{Hmac, Mac};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub code: String,
}

pub fn user(db: &Connection, uid: &str) -> Outcome<Value> {
    read_user(db, uid, user_row)
}

pub fn application_user(db: &Connection, uid: &str) -> Outcome<Value> {
    read_user(db, uid, |r| {
        let mut user = user_fields(r)?;
        user["is_admin"] = json!(r.get::<_, String>(3)? == "admin");
        Ok(user)
    })
}

fn read_user(
    db: &Connection,
    uid: &str,
    row: fn(&rusqlite::Row<'_>) -> rusqlite::Result<Value>,
) -> Outcome<Value> {
    Ok(db.query_row(
        "SELECT id,email,name,role,disabled,totp<>'',created_at FROM users WHERE id=?",
        [uid],
        row,
    )?)
}
pub fn user_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let mut user = user_fields(r)?;
    user["role"] = json!(r.get::<_, String>(3)?);
    Ok(user)
}

fn user_fields(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id":r.get::<_,String>(0)?,"email":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?,"disabled":r.get::<_,bool>(4)?,"tfa":r.get::<_,bool>(5)?,"created_at":r.get::<_,i64>(6)?}),
    )
}
pub fn app_for_key(db: &Connection, raw: &str, scope: &str) -> Outcome<String> {
    let (app,scopes):(String,String)=db.query_row("SELECT a.id,k.scopes FROM api_keys k JOIN applications a ON a.id=k.app_id JOIN users u ON u.id=a.owner_id WHERE k.hash=? AND k.revoked=0 AND u.disabled=0 AND u.role IN ('admin','developer')",[digest(raw)],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(Error::Unauthorized("API Key 无效或已撤销"))?;
    if !scope.is_empty() && !scopes.split(',').any(|s| s == scope) {
        return Err(Error::Forbidden("API Key 缺少所需权限"));
    }
    db.execute(
        "UPDATE api_keys SET last_used=unixepoch() WHERE hash=?",
        [digest(raw)],
    )?;
    Ok(app)
}
pub fn session(db: &Connection, raw: &str, app: &str) -> Outcome<(String, String)> {
    db.query_row("SELECT s.id,s.user_id FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=? AND s.app_id=? AND s.expires_at>unixepoch() AND u.disabled=0",params![digest(raw),app],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(Error::Unauthorized("会话已失效"))
}
fn activity(tx: &Transaction, uid: &str, app: &str, at: i64, login: bool) -> Outcome<()> {
    tx.execute("INSERT INTO user_activity_daily VALUES(?,?,?,?,?,?) ON CONFLICT(user_id,app_id,day) DO UPDATE SET logins=logins+excluded.logins,last_seen=MAX(last_seen,excluded.last_seen)",params![uid,app,at/86400*86400,login,at,at])?;
    Ok(())
}

pub fn verify_code(
    tx: &Transaction,
    key: &[u8; 32],
    uid: &str,
    enc: &str,
    code: &str,
    at: i64,
) -> Outcome<()> {
    if code.is_empty() {
        return Err(Error::NeedsCode);
    }
    if let Some(step) = matched_totp(key, enc, code, at)?
        && tx.execute(
            "UPDATE users SET last_totp=? WHERE id=? AND last_totp<?",
            params![step, uid, step],
        )? == 1
    {
        return Ok(());
    }
    if tx.execute(
        "DELETE FROM backup_codes WHERE user_id=? AND hash=?",
        params![uid, digest(code)],
    )? == 1
    {
        Ok(())
    } else {
        Err(Error::Unauthorized("验证码无效、已使用或已过期"))
    }
}

pub fn matched_totp(key: &[u8; 32], enc: &str, code: &str, at: i64) -> Outcome<Option<i64>> {
    if enc.is_empty() || code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    let secret = open(key, enc).map_err(|_| Error::Internal)?;
    let raw = data_encoding::BASE32_NOPAD
        .decode(&secret)
        .map_err(|_| Error::Internal)?;
    for step in at / 30 - 1..=at / 30 + 1 {
        let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&raw).map_err(|_| Error::Internal)?;
        mac.update(&step.to_be_bytes());
        let bytes = mac.finalize().into_bytes();
        let i = (bytes[19] & 15) as usize;
        let n = u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) & 0x7fff_ffff;
        if bool::from(
            format!("{:06}", n % 1_000_000)
                .as_bytes()
                .ct_eq(code.as_bytes()),
        ) {
            return Ok(Some(step));
        }
    }
    Ok(None)
}

pub fn login(
    store: &mut Store,
    input: Login,
    key: Option<String>,
    ip: String,
    agent: String,
    dummy: &str,
) -> Outcome<(Value, Option<String>)> {
    let tx = store.db.transaction()?;
    let app = match key {
        Some(key) => app_for_key(&tx, &key, "auth:login")?,
        None => "console".into(),
    };
    let found: Option<(String, String, bool, String)> = tx
        .query_row(
            "SELECT id,password,disabled,totp FROM users WHERE email=?",
            [input.email.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if !password_matches(
        &input.password,
        found.as_ref().map(|u| u.1.as_str()).unwrap_or(dummy),
    ) {
        return Err(Error::Unauthorized("邮箱或密码不正确"));
    }
    let (uid, _, disabled, enc) = found.ok_or(Error::Unauthorized("邮箱或密码不正确"))?;
    if disabled {
        return Err(Error::Forbidden("账户不可用，请联系管理员"));
    }
    let at: i64 = tx.query_row("SELECT unixepoch()", [], |r| r.get(0))?;
    if !enc.is_empty() {
        verify_code(&tx, &store.key, &uid, &enc, input.code.trim(), at)?;
    }
    let out = mint(&tx, &uid, &app, &ip, &agent, at)?;
    tx.commit()?;
    Ok(out)
}

pub fn mint(
    tx: &Transaction,
    uid: &str,
    app: &str,
    ip: &str,
    agent: &str,
    at: i64,
) -> Outcome<(Value, Option<String>)> {
    let console = app == "console";
    let raw = token();
    let ttl = if console { 604800 } else { 86400 };
    tx.execute(
        "INSERT INTO sessions VALUES(?,?,?,?,?,?,?,?,?)",
        params![id(), uid, app, digest(&raw), ip, agent, at, at, at + ttl],
    )?;
    activity(tx, uid, app, at, true)?;
    tx.execute(
        "INSERT INTO audit VALUES(?,?,?,?,?,?)",
        params![id(), uid, "auth.login", app, ip, at],
    )?;
    Ok(if console {
        (json!({"user":user(tx, uid)?}), Some(raw))
    } else {
        let user = application_user(tx, uid)?;
        (
            json!({"user":user,"access_token":raw,"token_type":"Bearer","expires_in":ttl}),
            None,
        )
    })
}

pub enum SessionAction {
    Read,
    Heartbeat,
    Logout,
}
pub fn use_session(
    store: &mut Store,
    key: Option<String>,
    raw: String,
    action: SessionAction,
) -> Outcome<Value> {
    let tx = store.db.transaction()?;
    let console = key.is_none();
    let app = match key {
        Some(k) => app_for_key(
            &tx,
            &k,
            if matches!(action, SessionAction::Logout) {
                ""
            } else {
                "session:read"
            },
        )?,
        None => "console".into(),
    };
    let (sid, uid) = session(&tx, &raw, &app)?;
    let body = match action {
        SessionAction::Read => {
            if console {
                user(&tx, &uid)?
            } else {
                json!({"app_id":app,"session_id":sid,"user":application_user(&tx, &uid)?})
            }
        }
        SessionAction::Heartbeat => {
            let at: i64 = tx.query_row("SELECT unixepoch()", [], |r| r.get(0))?;
            tx.execute(
                "UPDATE sessions SET last_seen=? WHERE id=?",
                params![at, sid],
            )?;
            activity(&tx, &uid, &app, at, false)?;
            json!({"ok":true})
        }
        SessionAction::Logout => {
            tx.execute("DELETE FROM sessions WHERE id=?", [sid])?;
            json!({"ok":true})
        }
    };
    tx.commit()?;
    Ok(body)
}
