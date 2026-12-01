use super::{
    security::{Body, audit, console, now},
    *,
};
use axum::{
    extract::{Path, Query},
    routing::put,
};
use rusqlite::{Transaction, params};
use serde::Deserialize;
use std::{collections::HashSet, sync::LazyLock};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/profile", get(profile).put(save_profile))
        .route("/api/admin/analytics", get(analytics))
        .route("/api/admin/directory", get(directory))
        .route("/api/admin/users/{id}", get(detail))
        .route("/api/admin/users/{id}/annotations", put(annotate))
}
type Reply = Outcome<Json<Value>>;
fn records(tx: &Transaction, sql: &str, args: impl rusqlite::Params) -> Outcome<Vec<Value>> {
    let mut q = tx.prepare(sql)?;
    let mut rows = q.query(args)?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(
            serde_json::from_str(r.get_ref(0)?.as_str().map_err(|_| Error::Internal)?)
                .map_err(|_| Error::Internal)?,
        )
    }
    Ok(out)
}
fn one(tx: &Transaction, sql: &str, args: impl rusqlite::Params) -> Outcome<Value> {
    records(tx, sql, args)?
        .pop()
        .ok_or(Error::NotFound("用户不存在"))
}
fn read_profile(tx: &Transaction, uid: &str) -> Outcome<Value> {
    one(
        tx,
        "SELECT json_object('name',u.name,'phone',ifnull(p.phone,''),'organization',ifnull(p.organization,''),'department',ifnull(p.department,''),'job_title',ifnull(p.job_title,''),'location',ifnull(p.location,''),'bio',ifnull(p.bio,''),'locale',ifnull(p.locale,'zh-CN'),'time_zone',ifnull(p.time_zone,'Asia/Shanghai'),'revision',ifnull(p.revision,0),'updated_at',ifnull(p.updated_at,0)) FROM users u LEFT JOIN user_profiles p ON u.id=p.user_id WHERE u.id=?",
        [uid],
    )
}
async fn profile(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s, h, false, |tx, a, _| Ok(Json(read_profile(tx, &a.uid)?))).await
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Profile {
    name: String,
    phone: String,
    organization: String,
    department: String,
    job_title: String,
    location: String,
    bio: String,
    locale: String,
    time_zone: String,
    expected_revision: Option<i64>,
    #[serde(rename = "revision")]
    _revision: i64,
    #[serde(rename = "updated_at")]
    _updated_at: i64,
}
static LOCALE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^[a-z]{2,3}(-[A-Z][a-zA-Z]{1,7})?(-[A-Z]{2})?$").unwrap());
impl Profile {
    fn validate(&mut self) -> bool {
        for (v, max) in [
            (&mut self.name, 80),
            (&mut self.phone, 32),
            (&mut self.organization, 160),
            (&mut self.department, 120),
            (&mut self.job_title, 120),
            (&mut self.location, 160),
            (&mut self.bio, 1000),
            (&mut self.locale, 35),
            (&mut self.time_zone, 80),
        ] {
            *v = v.trim().into();
            if v.len() > max || v.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                return false;
            }
        }
        !self.name.is_empty()
            && self.expected_revision.is_some_and(|r| r >= 0)
            && self
                .phone
                .bytes()
                .all(|b| b.is_ascii_digit() || b"+() .-".contains(&b))
            && LOCALE.is_match(&self.locale)
            && self.time_zone.parse::<chrono_tz::Tz>().is_ok()
    }
}
async fn save_profile(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Profile>,
) -> Reply {
    let Json(mut p) = b.map_err(|_| Error::Invalid)?;
    console(s,h,false,move|tx,a,_|{if !p.validate(){return Err(Error::BadRequest("资料格式无效，请检查姓名、电话、语言、时区和版本"))}
 tx.execute("INSERT INTO user_profiles(user_id) VALUES(?) ON CONFLICT DO NOTHING",[&a.uid])?;
 if tx.execute("UPDATE user_profiles SET phone=?,organization=?,department=?,job_title=?,location=?,bio=?,locale=?,time_zone=?,revision=revision+1,updated_at=unixepoch() WHERE user_id=? AND revision=?",params![p.phone,p.organization,p.department,p.job_title,p.location,p.bio,p.locale,p.time_zone,a.uid,p.expected_revision])?!=1{return Err(Error::Conflict("资料已被其他页面修改，请重新加载后再保存"))}
 tx.execute("UPDATE users SET name=? WHERE id=?",params![p.name,a.uid])?;audit(tx,&a.uid,"profile.update",&a.uid,ip)?;Ok(Json(read_profile(tx,&a.uid)?))}).await
}
fn notes(tx: &Transaction, uid: &str) -> Outcome<Value> {
    one(
        tx,
        "SELECT json_object('tags',json(ifnull(n.tags,'[]')),'notes',ifnull(n.notes,''),'revision',ifnull(n.revision,0),'updated_at',ifnull(n.updated_at,0)) FROM users u LEFT JOIN user_annotations n ON n.user_id=u.id WHERE u.id=?",
        [uid],
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Notes {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    notes: String,
    expected_revision: i64,
}
async fn annotate(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    Path(uid): Path<String>,
    h: HeaderMap,
    b: Body<Notes>,
) -> Reply {
    let Json(mut i) = b.map_err(|_| Error::Invalid)?;
    console(s,h,true,move|tx,a,_|{i.notes=i.notes.trim().into();let mut seen=HashSet::new();for t in &mut i.tags{*t=t.trim().into();if t.is_empty()||t.len()>48||t.chars().any(char::is_control)||!seen.insert(t.clone()){return Err(Error::BadRequest("标签为空、重复或过长"))}}
 if i.tags.len()>12||i.notes.len()>2000||i.expected_revision<0{return Err(Error::Invalid)}
 notes(tx,&uid)?;tx.execute("INSERT INTO user_annotations(user_id) VALUES(?) ON CONFLICT DO NOTHING",[&uid])?;
 if tx.execute("UPDATE user_annotations SET tags=?,notes=?,revision=revision+1,updated_at=unixepoch() WHERE user_id=? AND revision=?",params![json!(i.tags).to_string(),i.notes,uid,i.expected_revision])?!=1{return Err(Error::Conflict("用户标签已被修改，请重新加载"))}audit(tx,&a.uid,"user.annotate",&uid,ip)?;Ok(Json(notes(tx,&uid)?))}).await
}

fn stats(tx: &Transaction, uid: Option<&str>, at: i64) -> Outcome<Value> {
    let day = at / 86400 * 86400;
    let start = day - 29 * 86400;
    let mut summary = one(
        tx,
        "SELECT json_object('total_users',count(*),'enabled_users',count(*) FILTER(WHERE disabled=0),'disabled_users',count(*) FILTER(WHERE disabled=1),'tfa_users',count(*) FILTER(WHERE totp<>''),'new_users_30d',count(*) FILTER(WHERE created_at BETWEEN ?2 AND ?3)) FROM users WHERE ?1 IS NULL OR id=?1",
        params![uid, start, at],
    )?;
    let active = one(
        tx,
        "SELECT json_object('active_today',count(DISTINCT user_id) FILTER(WHERE day=?3),'active_7d',count(DISTINCT user_id) FILTER(WHERE day>=?3-6*86400),'active_30d',count(DISTINCT user_id),'logins_30d',coalesce(sum(logins),0)) FROM user_activity_daily WHERE (?1 IS NULL OR user_id=?1) AND day BETWEEN ?2 AND ?3",
        params![uid, start, day],
    )?;
    summary
        .as_object_mut()
        .ok_or(Error::Internal)?
        .extend(active.as_object().ok_or(Error::Internal)?.clone());
    summary["last_seen"] = tx.query_row(
        "SELECT coalesce(max(last_seen),0) FROM user_activity_daily WHERE ?1 IS NULL OR user_id=?1",
        [uid],
        |r| Ok(json!(r.get::<_, i64>(0)?)),
    )?;
    summary["online_users"]=tx.query_row("SELECT count(DISTINCT s.user_id) FROM sessions s JOIN users u ON s.user_id=u.id WHERE (?1 IS NULL OR s.user_id=?1) AND u.disabled=0 AND s.expires_at>?2 AND s.last_seen>?2-120",params![uid,at],|r|Ok(json!(r.get::<_,i64>(0)?)))?;
    let days = records(
        tx,
        "WITH RECURSIVE days(d) AS (SELECT ?2 UNION ALL SELECT d+86400 FROM days WHERE d<?3), a AS (SELECT day,count(DISTINCT user_id) n,sum(logins) l FROM user_activity_daily WHERE day BETWEEN ?2 AND ?3 AND (?1 IS NULL OR user_id=?1) GROUP BY day), u AS (SELECT created_at/86400*86400 day,count(*) n FROM users WHERE created_at BETWEEN ?2 AND ?4 AND (?1 IS NULL OR id=?1) GROUP BY day) SELECT json_object('date',date(d,'unixepoch'),'active',ifnull(a.n,0),'logins',ifnull(a.l,0),'new_users',ifnull(u.n,0)) FROM days LEFT JOIN a ON a.day=d LEFT JOIN u ON u.day=d ORDER BY d",
        params![uid, start, day, at],
    )?;
    let apps = records(
        tx,
        "SELECT json_object('id',app_id,'name',CASE WHEN app_id='console' THEN 'Auth 控制台' ELSE coalesce(a.name,'历史应用') END,'active_users',count(DISTINCT user_id),'logins',sum(logins)) FROM user_activity_daily d LEFT JOIN applications a ON a.id=d.app_id WHERE (?1 IS NULL OR user_id=?1) AND day BETWEEN ?2 AND ?3 GROUP BY app_id ORDER BY count(DISTINCT user_id) DESC,sum(logins) DESC,app_id LIMIT 20",
        params![uid, start, day],
    )?;
    let roles = records(
        tx,
        "SELECT json_object('name',role,'count',count(*)) FROM users WHERE ?1 IS NULL OR id=?1 GROUP BY role ORDER BY role",
        [uid],
    )?;
    Ok(
        json!({"generated_at":at,"timezone":"UTC","summary":summary,"days":days,"apps":apps,"roles":roles}),
    )
}
async fn analytics(State(s): State<App>, h: HeaderMap) -> Reply {
    console(s, h, true, |tx, _, _| Ok(Json(stats(tx, None, now(tx)?)?))).await
}
async fn detail(State(s): State<App>, Path(uid): Path<String>, h: HeaderMap) -> Reply {
    console(s,h,true,move|tx,_,_|{let profile=read_profile(tx,&uid)?;let at=now(tx)?;let audits=records(tx,"SELECT json_object('action',a.action,'detail',a.detail,'ip',a.ip,'created_at',a.created_at,'email',u.email) FROM audit a JOIN users u ON u.id=a.user_id WHERE a.user_id=? ORDER BY a.created_at DESC,a.id DESC LIMIT 50",[&uid])?;let sessions=records(tx,"SELECT json_object('id',s.id,'app_id',app_id,'app_name',coalesce(a.name,'Auth 控制台'),'ip',ip,'agent',agent,'last_seen',last_seen,'created_at',s.created_at,'expires_at',expires_at,'online',json(iif(u.disabled=0 AND last_seen>?2-120,'true','false'))) FROM sessions s JOIN users u ON u.id=s.user_id LEFT JOIN applications a ON a.id=s.app_id WHERE user_id=?1 AND expires_at>?2 ORDER BY last_seen DESC LIMIT 50",params![uid,at])?;
 Ok(Json(json!({"user":accounts::user(tx,&uid)?,"profile":profile,"annotations":notes(tx,&uid)?,"analytics":stats(tx,Some(&uid),at)?,"audits":audits,"sessions":sessions})))}).await
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Filter {
    page: Option<u32>,
    q: String,
    state: String,
    role: String,
}
async fn directory(State(s): State<App>, h: HeaderMap, Query(i): Query<Filter>) -> Reply {
    console(s,h,true,move|tx,_,_|{let page=i.page.unwrap_or(1);let q=i.q.trim();if !(1..=1_000_000).contains(&page)||q.len()>160||!matches!(i.role.as_str(),""|"admin"|"developer"|"user")||!matches!(i.state.as_str(),""|"enabled"|"disabled"|"online"){return Err(Error::Invalid)}let at=now(tx)?;
 let from=" FROM users u LEFT JOIN user_profiles p ON u.id=p.user_id LEFT JOIN user_annotations n ON u.id=n.user_id WHERE (?1='' OR instr(lower(u.name),lower(?1)) OR instr(lower(u.email),lower(?1)) OR instr(lower(p.organization),lower(?1)) OR instr(lower(p.department),lower(?1)) OR instr(lower(n.tags),lower(?1))) AND (?2='' OR u.role=?2) AND (?3='' OR (?3='enabled' AND u.disabled=0) OR (?3='disabled' AND u.disabled=1) OR (?3='online' AND u.disabled=0 AND EXISTS(SELECT 1 FROM sessions WHERE user_id=u.id AND expires_at>?4 AND last_seen>?4-120)))";
 let total:i64=tx.query_row(&format!("SELECT count(*){from}"),params![q,i.role,i.state,at],|r|r.get(0))?;
 let items=records(tx,&format!("SELECT json_object('user',json_object('id',u.id,'email',u.email,'name',u.name,'role',u.role,'created_at',u.created_at,'disabled',json(iif(u.disabled,'true','false')),'tfa',json(iif(u.totp<>'','true','false'))),'organization',ifnull(p.organization,''),'department',ifnull(p.department,''),'tags',json(ifnull(n.tags,'[]')),'last_seen',ifnull((SELECT max(last_seen) FROM user_activity_daily WHERE user_id=u.id),0),'online',json(iif(u.disabled=0 AND EXISTS(SELECT 1 FROM sessions WHERE user_id=u.id AND expires_at>?4 AND last_seen>?4-120),'true','false'))){from} ORDER BY u.created_at DESC,u.id LIMIT 25 OFFSET ?5"),params![q,i.role,i.state,at,(page-1)*25])?;
 Ok(Json(json!({"items":items,"total":total,"page":page,"page_size":25,"generated_at":at})))}).await
}
