use super::*;
use axum::{extract::Query, response::Redirect};
use rusqlite::Transaction;
use std::collections::HashMap;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/auth/oauth/{provider}/start", post(start))
        .route("/v1/auth/oauth/{provider}/start", post(third))
        .route("/api/auth/oauth/launch", get(launch))
        .route("/api/auth/oauth/{provider}/callback", get(callback))
        .route("/api/auth/oauth/pending", get(pending))
        .route("/api/auth/oauth/complete", post(complete))
        .route("/api/auth/oauth/cancel", post(cancel))
}
fn endpoints(p: &str) -> Outcome<(&'static str, &'static str, &'static str, &'static str)> {
    match p {
        "google" => Ok((
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://openidconnect.googleapis.com/v1/userinfo",
            "openid email profile",
        )),
        "github" => Ok((
            "https://github.com/login/oauth/authorize",
            "https://github.com/login/oauth/access_token",
            "https://api.github.com/user",
            "read:user user:email",
        )),
        _ => Err(Error::NotFound("不支持的登录服务")),
    }
}
fn put_flow(
    tx: &Transaction,
    k: &[u8; 32],
    p: &str,
    phase: &str,
    browser: &str,
    f: &Flow,
    ttl: i64,
) -> Outcome<String> {
    let raw = credentials::token();
    let enc = credentials::seal(k, &serde_json::to_vec(f).map_err(|_| Error::Internal)?)
        .map_err(|_| Error::Internal)?;
    tx.execute("DELETE FROM oauth_flows WHERE expires_at<=unixepoch()", [])?;
    tx.execute("INSERT INTO oauth_flows(hash,provider,phase,browser_hash,payload,expires_at) VALUES(?,?,?,?,?,unixepoch()+?)",params![credentials::digest(&raw),p,phase,browser,enc,ttl])?;
    Ok(raw)
}
fn consume(tx: &Transaction, raw: &str, phase: &str) -> Outcome<()> {
    if tx.execute(
        "DELETE FROM oauth_flows WHERE hash=? AND phase=? AND expires_at>unixepoch()",
        params![credentials::digest(raw), phase],
    )? != 1
    {
        return Err(invalid());
    }
    Ok(())
}
fn cookie(h: &HeaderMap, name: &str) -> String {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|v| v.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
        .unwrap_or_default()
}
const PENDING: &str = "auth_oauth_pending";
fn set(
    res: &mut Response,
    name: &str,
    value: &str,
    path: &str,
    age: i64,
    secure: bool,
) -> Outcome<()> {
    res.headers_mut().append(
        header::SET_COOKIE,
        format!(
            "{name}={value}; Path={path}; Max-Age={age}; HttpOnly; SameSite=Lax{}",
            if secure { "; Secure" } else { "" }
        )
        .parse()
        .map_err(|_| Error::Internal)?,
    );
    Ok(())
}
fn failure(origin: &str, code: &str) -> Response {
    Redirect::to(&format!("{origin}/?oauth_error={code}")).into_response()
}
fn authorize(
    tx: &Transaction,
    k: &[u8; 32],
    origin: &str,
    p: &str,
    c: &Config,
    mut f: Flow,
) -> Outcome<(String, String, String)> {
    if !c.enabled {
        return Err(Error::Conflict("此登录服务尚未启用"));
    }
    let (authorize, _, _, scope) = endpoints(p)?;
    let browser = credentials::token();
    f.verifier = credentials::token();
    f.config_hash = fingerprint(c)?;
    let state = put_flow(
        tx,
        k,
        p,
        "authorize",
        &credentials::digest(&browser),
        &f,
        600,
    )?;
    let mut u = Url::parse(authorize).map_err(|_| Error::Internal)?;
    u.query_pairs_mut().extend_pairs([
        ("client_id", c.client_id.as_str()),
        (
            "redirect_uri",
            &format!("{origin}/api/auth/oauth/{p}/callback"),
        ),
        ("response_type", "code"),
        ("scope", scope),
        ("state", &state),
        ("code_challenge", &credentials::challenge(&f.verifier)),
        ("code_challenge_method", "S256"),
    ]);
    if p == "google" {
        u.query_pairs_mut().append_pair("prompt", "select_account");
    }
    Ok((
        u.into(),
        format!("auth_oauth_{}", &credentials::digest(&state)[..16]),
        browser,
    ))
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Start {
    intent: String,
    password: String,
    code: String,
}
async fn start(
    State(s): State<App>,
    Path(p): Path<String>,
    h: HeaderMap,
    b: Body<Start>,
) -> Outcome<Response> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let origin = s.origin.clone();
    let (url, n, v) = s
        .call(move |st| {
            let tx = st.db.transaction()?;
            let c = config(&tx, &st.key, &p)?;
            let mut f = Flow {
                intent: if i.intent.is_empty() {
                    "login".into()
                } else {
                    i.intent
                },
                ..Default::default()
            };
            match f.intent.as_str() {
                "bind" => {
                    let raw = console_cookie(&h).ok_or_else(invalid)?;
                    (f.session_id, f.user_id) = accounts::session(&tx, &raw, "console")?;
                    reauth(&tx, &st.key, &f.user_id, &i.password, &i.code)?;
                    f.security = security_hash(&tx, &f.user_id)?
                }
                "login" => (),
                _ => return Err(Error::Invalid),
            }
            let out = authorize(&tx, &st.key, &origin, &p, &c, f)?;
            tx.commit()?;
            Ok(out)
        })
        .await?;
    let mut res = Json(json!({"authorization_url":url})).into_response();
    set(&mut res, &n, &v, "/", 600, s.secure)?;
    Ok(res)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Third {
    redirect_uri: String,
    state: String,
    code_challenge: String,
    code_challenge_method: String,
}
async fn third(State(s): State<App>, Path(p): Path<String>, h: HeaderMap, b: Body<Third>) -> Reply {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let raw_key = string(&h, "x-api-key");
    let launch = s
        .call(move |st| {
            let tx = st.db.transaction()?;
            let aid = accounts::app_for_key(&tx, &raw_key, "auth:login")?;
            let c = config(&tx, &st.key, &p)?;
            if !c.enabled {
                return Err(Error::Conflict("此登录服务尚未启用"));
            }
            if i.code_challenge_method != "S256"
                || i.code_challenge.len() != 43
                || !i
                    .code_challenge
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                || !(16..=256).contains(&i.state.len())
            {
                return Err(Error::Invalid);
            }
            let f = Flow {
                intent: "login".into(),
                app_id: aid,
                key_hash: credentials::digest(&raw_key),
                config_hash: fingerprint(&c)?,
                redirect_uri: i.redirect_uri,
                client_state: i.state,
                challenge: i.code_challenge,
                ..Default::default()
            };
            app_allowed(&tx, &f, false)
                .map_err(|_| Error::Forbidden("回调地址未登记或应用无权登录"))?;
            let raw = put_flow(&tx, &st.key, &p, "launch", "", &f, 300)?;
            tx.commit()?;
            Ok(raw)
        })
        .await?;
    Ok(Json(
        json!({"authorization_url":format!("{}/api/auth/oauth/launch?request={launch}",s.origin),"expires_in":300}),
    ))
}
async fn launch(
    State(s): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Outcome<Response> {
    let origin = s.origin.clone();
    let result = s
        .call(move |st| {
            let raw = q.get("request").ok_or_else(invalid)?;
            let tx = st.db.transaction()?;
            let (p, _, f) = flow(&tx, &st.key, raw, "launch")?;
            let c = check_flow(&tx, &st.key, &p, &f)?;
            consume(&tx, raw, "launch")?;
            let out = authorize(&tx, &st.key, &origin, &p, &c, f)?;
            tx.commit()?;
            Ok(out)
        })
        .await;
    let Ok((url, n, v)) = result else {
        return Ok(failure(&s.origin, "invalid_state"));
    };
    let mut res = Redirect::to(&url).into_response();
    set(&mut res, &n, &v, "/", 600, s.secure)?;
    Ok(res)
}

async fn json_response(request: reqwest::RequestBuilder) -> anyhow::Result<Value> {
    let mut r = request.send().await?;
    anyhow::ensure!(r.status() == StatusCode::OK, "provider status");
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        anyhow::ensure!(
            bytes.len() + chunk.len() <= 1024 * 1024,
            "oversize provider response"
        );
        bytes.extend_from_slice(&chunk)
    }
    Ok(serde_json::from_slice(&bytes)?)
}
async fn identity(
    origin: &str,
    p: &str,
    c: &Config,
    code: &str,
    verifier: &str,
) -> anyhow::Result<(String, String, String)> {
    let (_, token, user, _) = endpoints(p).map_err(|_| anyhow::anyhow!("unknown provider"))?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Auth-Center")
        .build()?;
    let cb = format!("{origin}/api/auth/oauth/{p}/callback");
    let token = json_response(
        client
            .post(token)
            .header(header::ACCEPT, "application/json")
            .form(&[
                ("client_id", c.client_id.as_str()),
                ("client_secret", &c.client_secret),
                ("code", code),
                ("grant_type", "authorization_code"),
                ("redirect_uri", &cb),
                ("code_verifier", verifier),
            ]),
    )
    .await?;
    anyhow::ensure!(
        token["error"].as_str().unwrap_or("").is_empty()
            && token["token_type"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("bearer")),
        "invalid token"
    );
    let bearer = token["access_token"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("missing token"))?;
    let profile = json_response(client.get(user).bearer_auth(bearer)).await?;
    let (subject, email) = if p == "google" {
        anyhow::ensure!(profile["email_verified"] == true, "unverified");
        (
            profile["sub"].as_str().unwrap_or("").to_owned(),
            profile["email"].as_str().unwrap_or("").to_owned(),
        )
    } else {
        let id = profile["id"]
            .as_i64()
            .filter(|v| *v > 0)
            .ok_or_else(|| anyhow::anyhow!("invalid identity"))?;
        let emails = json_response(
            client
                .get("https://api.github.com/user/emails")
                .bearer_auth(bearer),
        )
        .await?;
        let email = emails
            .as_array()
            .and_then(|l| {
                l.iter()
                    .find(|e| e["primary"] == true && e["verified"] == true)
            })
            .and_then(|e| e["email"].as_str())
            .unwrap_or("");
        (id.to_string(), email.into())
    };
    let email = email.trim().to_lowercase();
    anyhow::ensure!(
        !subject.is_empty()
            && subject.len() <= 255
            && email.len() <= 254
            && !email.contains(['<', '>'])
            && email_address::EmailAddress::is_valid(&email),
        "invalid profile"
    );
    let mut name = profile["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        name = profile["login"].as_str().unwrap_or("").trim()
    }
    if name.is_empty() || name.len() > 80 {
        name = email.split('@').next().unwrap_or("新用户")
    }
    if name.len() > 80 {
        name = "新用户"
    }
    let name = name.to_owned();
    Ok((subject, email, name))
}
async fn callback(
    State(s): State<App>,
    Path(p): Path<String>,
    h: HeaderMap,
    Query(mut q): Query<HashMap<String, String>>,
) -> Outcome<Response> {
    let raw = q.remove("state").unwrap_or_default();
    let n = format!("auth_oauth_{}", &credentials::digest(&raw)[..16]);
    let browser = cookie(&h, &n);
    let result = s
        .call(move |st| {
            let tx = st.db.transaction()?;
            let (provider, b, f) = flow(&tx, &st.key, &raw, "authorize")?;
            if p != provider || browser.is_empty() || credentials::digest(&browser) != b {
                return Err(invalid());
            }
            consume(&tx, &raw, "authorize")?;
            tx.commit()?;
            // Distinguish a valid, now-consumed state from a stale provider configuration.
            let c = config(&st.db, &st.key, &p).and_then(|c| {
                if c.enabled && fingerprint(&c)? == f.config_hash {
                    Ok(c)
                } else {
                    Err(invalid())
                }
            });
            Ok((p, c, f))
        })
        .await;
    let Ok((p, c, mut f)) = result else {
        return Ok(failure(&s.origin, "invalid_state"));
    };
    let work = async {
        let c = c.map_err(|_| "config_changed")?;
        if q.get("error").is_some_and(|e| !e.is_empty()) {
            return Err("cancelled");
        }
        let code = q
            .get("code")
            .filter(|v| !v.is_empty() && v.len() <= 4096)
            .ok_or("provider_failed")?;
        (f.subject, f.email, f.name) = tokio::time::timeout(
            Duration::from_secs(25),
            identity(&s.origin, &p, &c, code, &f.verifier),
        )
        .await
        .map_err(|_| "provider_failed")?
        .map_err(|_| "provider_failed")?;
        f.verifier.clear();
        s.call(move |st| {
            let tx = st.db.transaction()?;
            let c = check_flow(&tx, &st.key, &p, &f)?;
            if f.intent == "login" {
                let uid: Option<String> = tx
                    .query_row(
                        "SELECT user_id FROM oauth_identities WHERE provider=? AND subject=?",
                        params![p, f.subject],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(uid) = uid {
                    f.security = security_hash(&tx, &uid)?;
                    f.user_id = uid;
                } else if tx
                    .prepare("SELECT 1 FROM users WHERE email=?")?
                    .exists([&f.email])?
                {
                    return Err(Error::Conflict("binding_required"));
                } else if !c.allow_signup || app_allowed(&tx, &f, true).is_err() {
                    return Err(Error::Conflict("registration_disabled"));
                }
            }
            let raw = put_flow(&tx, &st.key, &p, "pending", "", &f, 300)?;
            tx.commit()?;
            Ok(raw)
        })
        .await
        .map_err(|e| match e {
            Error::Conflict(s) => s,
            _ => "unavailable",
        })
    }
    .await;
    let mut res = match work {
        Ok(raw) => {
            let mut r = Redirect::to(&format!("{}/?oauth=complete", s.origin)).into_response();
            set(&mut r, PENDING, &raw, "/api/auth/oauth", 300, s.secure)?;
            r
        }
        Err(code) => failure(&s.origin, code),
    };
    set(&mut res, &n, "", "/", 0, s.secure)?;
    Ok(res)
}

fn checked(tx: &Transaction, k: &[u8; 32], h: &HeaderMap) -> Outcome<(String, String, Flow)> {
    let raw = cookie(h, PENDING);
    let (p, _, f) = flow(tx, k, &raw, "pending")?;
    let c = check_flow(tx, k, &p, &f)?;
    if f.user_id.is_empty() {
        if !c.allow_signup || f.intent != "login" {
            return Err(invalid());
        }
        app_allowed(tx, &f, true)?;
    } else {
        if security_hash(tx, &f.user_id)? != f.security {
            return Err(invalid());
        }
        if f.intent == "bind" {
            let (sid, uid) =
                accounts::session(tx, &console_cookie(h).ok_or_else(invalid)?, "console")?;
            if sid != f.session_id || uid != f.user_id {
                return Err(invalid());
            }
        } else if f.intent != "login"
            || !tx
                .prepare(
                    "SELECT 1 FROM oauth_identities WHERE provider=? AND subject=? AND user_id=?",
                )?
                .exists(params![p, f.subject, f.user_id])?
        {
            return Err(invalid());
        }
    }
    Ok((raw, p, f))
}
async fn pending(State(s): State<App>, h: HeaderMap) -> Reply {
    s.call(move|st|{let tx=st.db.transaction()?;let(_,p,f)=checked(&tx,&st.key,&h)?;let tfa=!f.user_id.is_empty()&&f.intent=="login"&&accounts::user(&tx,&f.user_id)?["tfa"]==true;let app:String=if f.app_id.is_empty(){String::new()}else{tx.query_row("SELECT name FROM applications WHERE id=?",[&f.app_id],|r|r.get(0))?};Ok(Json(json!({"provider":p,"intent":f.intent,"email":f.email,"name":f.name,"requires_2fa":tfa,"requires_registration":f.user_id.is_empty(),"application":app})))}).await
}
async fn cancel(State(s): State<App>, h: HeaderMap) -> Outcome<Response> {
    let raw = cookie(&h, PENDING);
    s.call(move |st| {
        st.db.execute(
            "DELETE FROM oauth_flows WHERE hash=? AND phase='pending'",
            [credentials::digest(&raw)],
        )?;
        Ok(())
    })
    .await?;
    let mut res = ok().into_response();
    set(&mut res, PENDING, "", "/api/auth/oauth", 0, s.secure)?;
    Ok(res)
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Complete {
    code: String,
    password: String,
    name: String,
}
async fn complete(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Complete>,
) -> Outcome<Response> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let(out,session)=s.call(move|st|{let tx=st.db.transaction()?;let(raw,p,mut f)=checked(&tx,&st.key,&h)?;let at=security::now(&tx)?;
 // Persist the attempt even when factor verification or signup validation fails.
 tx.execute("UPDATE oauth_flows SET attempts=attempts+1 WHERE hash=?",[credentials::digest(&raw)])?;tx.commit()?;
 let tx=st.db.transaction()?;let signup=f.user_id.is_empty();if !signup&&f.intent=="login"{let enc:String=tx.query_row("SELECT totp FROM users WHERE id=?",[&f.user_id],|r|r.get(0))?;if !enc.is_empty(){accounts::verify_code(&tx,&st.key,&f.user_id,&enc,i.code.trim(),at).map_err(|_|Error::NeedsCode)?;}}
 consume(&tx,&raw,"pending")?;if signup{if i.name.trim().is_empty()||i.name.len()>80{return Err(Error::Invalid)}let hash=security::new_password(&i.password)?;f.user_id=credentials::id();if tx.execute("INSERT INTO users(id,email,name,password,role,created_at) VALUES(?,?,?,?,'user',unixepoch()) ON CONFLICT(email) DO NOTHING",params![f.user_id,f.email,i.name.trim(),hash])?!=1{return Err(Error::Conflict("邮箱已注册，请登录后绑定"))}}
 if signup||f.intent=="bind"{if tx.execute("INSERT INTO oauth_identities VALUES(?,?,?,?,unixepoch(),?) ON CONFLICT DO NOTHING",params![p,f.subject,f.user_id,f.email,credentials::id()])?!=1{return Err(Error::Conflict("此第三方身份已绑定"))}audit(&tx,&f.user_id,"oauth.bind",&p,ip)?;if f.intent=="bind"{tx.commit()?;return Ok((json!({"bound":true}),None))}audit(&tx,&f.user_id,"auth.register",&format!("oauth:{p}"),ip)?;f.security=security_hash(&tx,&f.user_id)?;}
 let out=if f.app_id.is_empty(){accounts::mint(&tx,&f.user_id,"console",&ip.ip().to_string(),&string(&h,"user-agent"),at)?}else{let grant=put_flow(&tx,&st.key,&p,"grant","",&f,60)?;let mut url=Url::parse(&f.redirect_uri).map_err(|_|Error::Internal)?;url.query_pairs_mut().append_pair("code",&grant).append_pair("state",&f.client_state);(json!({"redirect_url":url.as_str()}),None)};tx.commit()?;Ok(out)}).await?;
    let mut res = Json(out).into_response();
    set(&mut res, PENDING, "", "/api/auth/oauth", 0, s.secure)?;
    if let Some(raw) = session {
        res.headers_mut().append(
            header::SET_COOKIE,
            s.cookie(&raw, 604800)
                .parse()
                .map_err(|_| Error::Internal)?,
        );
    }
    Ok(res)
}
