use super::*;
use auth_core::Bootstrap;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use rusqlite::params;
use tower::ServiceExt;

// Exercise both credential types through the mounted routes on an isolated database.
struct Fixture {
    router: Router,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(
            dir.path(),
            Bootstrap {
                email: "admin@example.test",
                name: "管理员",
                password: "fixture-password",
            },
        )
        .unwrap();
        let db = &store.db;
        for (uid, role) in [("owner", "developer"), ("member", "user")] {
            db.execute("INSERT INTO users(id,email,name,password,role,created_at) VALUES(?,?,?,'unused',?,0)",
                params![uid,format!("{uid}@example.test"),uid,role]).unwrap();
        }
        let admin: String = db
            .query_row("SELECT id FROM users WHERE role='admin'", [], |r| r.get(0))
            .unwrap();
        for (app, owner) in [("first", "owner"), ("second", admin.as_str())] {
            db.execute(
                "INSERT INTO applications VALUES(?,?,'',?,0)",
                params![app, app, owner],
            )
            .unwrap();
        }
        for (key, app, scope) in [
            ("key-one", "first", "auth:login,auth:register,session:read"),
            ("key-two", "second", "session:read"),
            ("manage", "first", "permissions:manage"),
        ] {
            db.execute("INSERT INTO api_keys(id,app_id,name,prefix,hash,scopes,created_at) VALUES(?,?,'fixture','test',?,?,0)",
                params![key,app,credentials::digest(key),scope]).unwrap();
        }
        for (raw, uid, app) in [
            ("owner-cookie", "owner", "console"),
            ("admin-cookie", admin.as_str(), "console"),
            ("first-token", "member", "first"),
            ("admin-app", admin.as_str(), "first"),
        ] {
            db.execute(
                "INSERT INTO sessions VALUES(?,?,?,?,'','',0,0,unixepoch()+600)",
                params![raw, uid, app, credentials::digest(raw)],
            )
            .unwrap();
        }
        Self {
            router: super::super::router(store, "http://localhost", false).unwrap(),
            _dir: dir,
        }
    }

    async fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        data: Value,
        status: u16,
    ) -> Value {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .extension(ConnectInfo("127.0.0.1:4321".parse::<SocketAddr>().unwrap()))
            .header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .router
            .clone()
            .oneshot(request.body(Body::from(data.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status, "{method} {path}");
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    }
    async fn session(&self, key: &str, token: &str, status: u16) -> Value {
        self.request(
            "GET",
            "/v1/session",
            &[
                ("x-api-key", key),
                ("authorization", &format!("Bearer {token}")),
            ],
            Value::Null,
            status,
        )
        .await
    }
}

#[tokio::test]
async fn application_identity_reflects_current_role_and_requires_an_active_session() {
    let f = Fixture::new();
    let admin = &[("cookie", "auth_session=admin-cookie")];
    let current = f.session("key-one", "admin-app", 200).await;
    assert_eq!(current["user"]["is_admin"], true);
    assert!(current["user"].get("role").is_none());
    for (role, expected) in [("user", false), ("admin", true), ("developer", false)] {
        f.request(
            "PATCH",
            "/api/admin/users/member",
            admin,
            json!({"role":role,"disabled":false}),
            200,
        )
        .await;
        let view = f.session("key-one", "first-token", 200).await;
        assert_eq!(view["user"]["is_admin"], expected);
    }
    f.session("key-two", "first-token", 401).await;
    f.session("key-one", "admin-cookie", 401).await;
    f.session("manage", "first-token", 403).await;
    f.request(
        "POST",
        "/v1/auth/logout",
        &[
            ("x-api-key", "key-one"),
            ("authorization", "Bearer first-token"),
        ],
        Value::Null,
        200,
    )
    .await;
    f.session("key-one", "first-token", 401).await;
}

#[tokio::test]
async fn registration_and_login_return_application_identity() {
    let f = Fixture::new();
    let key = &[("x-api-key", "key-one")];
    let user = f
        .request(
            "POST",
            "/v1/auth/register",
            key,
            json!({"name":"新用户","email":"new@example.test","password":"fixture-password"}),
            201,
        )
        .await;
    assert_eq!(user["user"]["is_admin"], false);
    assert!(user["user"].get("role").is_none());
    for (email, expected) in [("new@example.test", false), ("admin@example.test", true)] {
        let login = f
            .request(
                "POST",
                "/v1/auth/login",
                key,
                json!({"email":email,"password":"fixture-password"}),
                200,
            )
            .await;
        assert_eq!(login["user"]["is_admin"], expected);
        assert!(login["user"].get("role").is_none());
    }
}

#[tokio::test]
async fn retired_permissions_are_unavailable_and_app_creation_requires_admin() {
    let f = Fixture::new();
    let owner = &[("cookie", "auth_session=owner-cookie")];
    let admin = &[("cookie", "auth_session=admin-cookie")];
    f.request(
        "POST",
        "/api/applications",
        owner,
        json!({"name":"new"}),
        403,
    )
    .await;
    f.request(
        "POST",
        "/api/applications",
        admin,
        json!({"name":"new"}),
        201,
    )
    .await;
    for scope in ["permissions:check", "permissions:manage"] {
        f.request(
            "POST",
            "/api/keys",
            admin,
            json!({"name":"retired","app_id":"first","scopes":[scope]}),
            400,
        )
        .await;
    }
    for path in [
        "/api/applications/first/permissions",
        "/v1/session/permissions",
        "/v1/permissions/orders.approve",
        "/v1/applications/first/members/member/roles",
    ] {
        f.request("GET", path, admin, Value::Null, 404).await;
    }
}
