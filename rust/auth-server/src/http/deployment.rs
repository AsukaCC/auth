use super::*;
use security::{Body, audit, console, reauth};
use serde::Deserialize;

pub(super) fn routes() -> Router<App> {
    Router::new().route("/api/admin/deployment", get(status).post(action))
}

// Only the Rust agent implements v2. Never send mutation requests to the Go
// agent left over from a pre-migration installation, even at the same path.
const BASE: &str = "http://deploy-agent/v2";

fn disconnected(enabled: bool) -> Response {
    Json(json!({"enabled":enabled,"connected":false,"managed":false,"pending":false,"locked":false,
        "rollback_allowed":false,"update_available":false,"current":null,"previous":null,
        "release":null,"job":null,"message": if enabled { "无法连接 Rust 部署代理，请在宿主机检查部署状态" } else { "当前部署未启用更新服务；首次升级须使用完整 Rust 安装包" }})).into_response()
}

async fn relay(request: reqwest::RequestBuilder, is_status: bool) -> Outcome<Response> {
    let mut response = match request.send().await {
        Ok(r) => r,
        Err(_) if is_status => return Ok(disconnected(true)),
        Err(_) => return Err(Error::Unavailable),
    };
    let status = response.status();
    if is_status && status == StatusCode::NOT_FOUND {
        return Ok(disconnected(true));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Unavailable)? {
        if bytes.len() + chunk.len() > 128 * 1024 {
            return Err(Error::Unavailable);
        }
        bytes.extend_from_slice(&chunk);
    }
    let payload: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Unavailable)?;
    if !payload.is_object() {
        return Err(Error::Unavailable);
    }
    Ok((status, Json(payload)).into_response())
}

async fn status(State(s): State<App>, h: HeaderMap) -> Outcome<Response> {
    console(s.clone(), h, true, |_, _, _| Ok(())).await?;
    match s.agent {
        None => Ok(disconnected(false)),
        Some(client) => relay(client.get(format!("{BASE}/status")), true).await,
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Action {
    action: String,
    version: String,
    sha256: String,
    expected_image: String,
    target_image: String,
    idempotency_key: String,
    allow_schema_upgrade: bool,
    password: String,
    code: String,
}

async fn action(
    State(s): State<App>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    b: Body<Action>,
) -> Outcome<Response> {
    let Json(i) = b.map_err(|_| Error::Invalid)?;
    let client = s.agent.clone();
    let enabled = client.is_some();
    let (path, payload) = console(s,h,true, move |tx,actor,key| {
        if !enabled { return Err(Error::Unavailable); }
        if i.action == "check" { return Ok(("check", json!({}))); }
        if !matches!(i.action.as_str(),"update"|"recover"|"rollback") || i.idempotency_key.is_empty() || i.idempotency_key.len()>128 || i.version.len()>80 || i.sha256.len()>64 || i.expected_image.len()>80 || i.target_image.len()>80 { return Err(Error::Invalid); }
        reauth(tx,key,&actor.uid,&i.password,&i.code)?;
        audit(tx,&actor.uid,"deployment.request",&format!("{}:{}",i.action,i.idempotency_key),ip)?;
        Ok(("jobs", json!({"action":i.action,"version":i.version,"sha256":i.sha256,"expected_image":i.expected_image,"target_image":i.target_image,"idempotency_key":i.idempotency_key,"allow_schema_upgrade":i.allow_schema_upgrade,"actor":actor.uid})))
    }).await?;
    // Credentials and client cookies never cross the deployment boundary.
    relay(
        client
            .ok_or(Error::Unavailable)?
            .post(format!("{BASE}/{path}"))
            .json(&payload),
        false,
    )
    .await
}
