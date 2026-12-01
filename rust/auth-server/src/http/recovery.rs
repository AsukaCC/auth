use super::{
    security::{Body, audit, clear_factors, console, new_password, ok},
    *,
};
use axum::extract::Path;
use lettre::{Message, SmtpTransport, Transport, transport::smtp::authentication::Credentials};
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/auth/reset", post(reset))
        .route("/api/auth/appeal", post(appeal))
        .route("/api/admin/appeals", get(list))
        .route("/api/admin/appeals/{id}/resolve", post(resolve))
        .route("/api/admin/mail", get(get_mail).put(put_mail))
        .route("/api/admin/mail/test", post(test_mail))
        .route("/api/auth/forgot", post(forgot))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reset {
    token: String,
    password: String,
}
async fn reset(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    body: Body<Reset>,
) -> Outcome<Json<Value>> {
    let Json(i) = body.map_err(|_| Error::Invalid)?;
    s.call(move|st|{let tx=st.db.transaction()?;let uid:String=tx.query_row("SELECT r.user_id FROM recovery r JOIN users u ON u.id=r.user_id WHERE r.hash=? AND r.used=0 AND r.expires_at>unixepoch() AND u.disabled=0",[credentials::digest(&i.token)],|r|r.get(0)).optional()?.ok_or(Error::BadRequest("找回链接无效或已过期"))?;
 let hash=new_password(&i.password)?;tx.execute("UPDATE users SET password=? WHERE id=?",params![hash,uid])?;tx.execute("DELETE FROM sessions WHERE user_id=?",[&uid])?;tx.execute("DELETE FROM recovery WHERE user_id=?",[&uid])?;audit(&tx,&uid,"password.recover","",ip)?;tx.commit()?;Ok(Json(json!({"message":"密码已重置，请重新登录。已启用的两步验证仍然有效。"})))}).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Appeal {
    email: String,
    contact: String,
    reason: String,
}
fn valid_text(v: &str, max: usize) -> bool {
    !v.trim().is_empty() && v.len() <= max
}
fn valid_email(v: &str) -> bool {
    v.len() <= 254
        && email_address::EmailAddress::is_valid(v)
        && !v.contains(['<', '>', '\r', '\n'])
}
async fn appeal(State(s): State<App>, b: Body<Appeal>) -> Outcome<Json<Value>> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    if !valid_email(&i.email) || !valid_text(&i.contact, 300) || !valid_text(&i.reason, 2000) {
        return Err(Error::BadRequest("请填写账户邮箱、可联系的方式和申诉说明"));
    }
    s.call(move|st|{st.db.execute("INSERT OR IGNORE INTO appeals(id,email,contact,reason,created_at) VALUES(?,?,?,?,unixepoch())",params![credentials::id(),i.email.to_lowercase(),i.contact,i.reason])?;Ok(Json(json!({"message":"申诉已提交，请等待管理员核实身份后联系你"})))}).await
}
async fn list(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Value>> {
    console(s,h,true,|tx,_,_|{let mut q=tx.prepare("SELECT id,email,contact,reason,status,note,created_at,resolved_at FROM appeals ORDER BY created_at DESC LIMIT 200")?;let rows=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"email":r.get::<_,String>(1)?,"contact":r.get::<_,String>(2)?,"reason":r.get::<_,String>(3)?,"status":r.get::<_,String>(4)?,"note":r.get::<_,String>(5)?,"created_at":r.get::<_,i64>(6)?,"resolved_at":r.get::<_,i64>(7)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;Ok(Json(Value::Array(rows)))}).await
}
fn issue(tx: &Transaction, uid: &str) -> Outcome<String> {
    let raw = credentials::token();
    tx.execute("DELETE FROM recovery WHERE user_id=?", [uid])?;
    tx.execute(
        "INSERT INTO recovery VALUES(?,?,?,unixepoch()+1800,0)",
        params![credentials::id(), uid, credentials::digest(&raw)],
    )?;
    Ok(raw)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    approve: bool,
    note: String,
    #[serde(default)]
    reset_2fa: bool,
}
async fn resolve(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    h: HeaderMap,
    b: Body<Decision>,
) -> Outcome<Json<Value>> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let origin = s.origin.clone();
    console(s,h,true,move|tx,a,_|{if !valid_text(&i.note,2000){return Err(Error::BadRequest("请填写核实结果与处理说明"))}let email:String=tx.query_row("SELECT email FROM appeals WHERE id=? AND status='pending'",[&id],|r|r.get(0)).optional()?.ok_or(Error::NotFound("待处理申诉不存在"))?;let mut out=ok();let status=if i.approve{let uid:String=tx.query_row("SELECT id FROM users WHERE email=? AND disabled=0",[&email],|r|r.get(0)).optional()?.ok_or(Error::NotFound("账户不存在或已停用"))?;
 if i.reset_2fa{if uid==a.uid{return Err(Error::BadRequest("请由其他管理员处理自己的验证器恢复申诉"))}clear_factors(tx,&uid)?;tx.execute("DELETE FROM sessions WHERE user_id=?",[&uid])?;}out.0["recovery_url"]=json!(format!("{origin}/?reset={}",issue(tx,&uid)?));"approved"}else{"rejected"};
 tx.execute("UPDATE appeals SET status=?,note=?,resolved_at=unixepoch() WHERE id=? AND status='pending'",params![status,i.note,id])?;audit(tx,&a.uid,&format!("appeal.{status}"),&format!("{email} reset_2fa={}",i.reset_2fa),ip)?;Ok(out)}).await
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Mail {
    enabled: bool,
    host: String,
    port: i64,
    username: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    password: String,
    from: String,
    tls: String,
    has_password: bool,
}
fn mail(db: &rusqlite::Connection, k: &[u8; 32]) -> Outcome<Mail> {
    let enc: Option<String> = db
        .query_row("SELECT value FROM settings WHERE key='mail'", [], |r| {
            r.get(0)
        })
        .optional()?;
    match enc {
        None => Ok(Mail {
            port: 587,
            tls: "starttls".into(),
            ..Default::default()
        }),
        Some(enc) => {
            serde_json::from_slice(&credentials::open(k, &enc).map_err(|_| Error::Internal)?)
                .map_err(|_| Error::Internal)
        }
    }
}
async fn get_mail(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Mail>> {
    console(s, h, true, |tx, _, k| {
        let mut m = mail(tx, k)?;
        m.has_password = !m.password.is_empty();
        m.password.clear();
        Ok(Json(m))
    })
    .await
}
async fn put_mail(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Mail>,
) -> Outcome<Json<Value>> {
    let Json(mut m) = b.map_err(|_| Error::Invalid)?;
    console(s,h,true,move|tx,a,k|{
        if m.enabled && (!valid_text(&m.host,253) || m.host.contains(['\r','\n',' ',':','/']) || !(1..=65535).contains(&m.port) || !valid_email(&m.from) || !matches!(m.tls.as_str(),"tls"|"starttls") || m.username.contains(['\r','\n'])) { return Err(Error::BadRequest("请填写有效的 SMTP 配置")); }
        if m.password.is_empty() { m.password=mail(tx,k)?.password; }
        m.has_password=false;
        let enc=credentials::seal(k,&serde_json::to_vec(&m).map_err(|_|Error::Internal)?).map_err(|_|Error::Internal)?;
        tx.execute("INSERT INTO settings VALUES('mail',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[enc])?;
        audit(tx,&a.uid,"mail.update",&m.host,ip)?;
        Ok(ok())
    }).await
}
async fn send(m: Mail, to: String, subject: &'static str, body: String) -> Outcome<()> {
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let msg = Message::builder()
            .from(m.from.parse()?)
            .to(to.parse()?)
            .subject(subject)
            .body(body)?;
        let mut builder = match m.tls.as_str() {
            "tls" => SmtpTransport::relay(&m.host)?,
            "starttls" => SmtpTransport::starttls_relay(&m.host)?,
            _ => anyhow::bail!("TLS mode"),
        }
        .port(m.port.try_into()?)
        .timeout(Some(Duration::from_secs(15)));
        if !m.username.is_empty() {
            builder = builder.credentials(Credentials::new(m.username, m.password))
        }
        builder.build().send(&msg)?;
        Ok(())
    })
    .await
    .map_err(|_| Error::Internal)?
    .map_err(|_| Error::Mail)
}
async fn test_mail(State(s): State<App>, h: HeaderMap) -> Outcome<Json<Value>> {
    let (m, to) = console(s, h, true, |tx, a, k| {
        let m = mail(tx, k)?;
        if !m.enabled {
            return Err(Error::BadRequest("请先保存并启用邮件配置"));
        }
        Ok((
            m,
            tx.query_row("SELECT email FROM users WHERE id=?", [&a.uid], |r| r.get(0))?,
        ))
    })
    .await?;
    send(m, to, "Auth Center SMTP test", "邮件配置测试成功。".into()).await?;
    Ok(ok())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forgot {
    email: String,
}
async fn forgot(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    b: Body<Forgot>,
) -> Outcome<Json<Value>> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let result = s
        .call(move |st| {
            let tx = st.db.transaction()?;
            let m = mail(&tx, &st.key)?;
            if !m.enabled {
                return Err(Error::Conflict("未配置邮件，请向管理员提交找回申诉"));
            }
            let user: Option<(String, String)> = tx
                .query_row(
                    "SELECT id,email FROM users WHERE email=? AND disabled=0",
                    [i.email.trim()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((uid, email)) = user else {
                return Ok(None);
            };
            let raw = issue(&tx, &uid)?;
            tx.commit()?;
            Ok(Some((m, uid, email, raw)))
        })
        .await?;
    if let Some((m,uid,email,raw))=result && send(m,email,"Auth Center password recovery",format!("请在 30 分钟内打开链接重设密码：\n{}/?reset={raw}\n如果不是你本人操作，请忽略此邮件。",s.origin)).await.is_err(){s.call(move|st|{let tx=st.db.transaction()?;audit(&tx,&uid,"recovery.mail_failed","SMTP",ip)?;tx.commit()?;Ok(())}).await?;}
    Ok(Json(
        json!({"message":"如邮箱存在，我们已发送找回链接，请检查收件箱或垃圾邮件"}),
    ))
}
