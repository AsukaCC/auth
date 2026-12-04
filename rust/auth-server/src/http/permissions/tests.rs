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
            ("key-one", "first", "permissions:check"),
            ("key-two", "second", "permissions:check"),
            ("old", "first", "session:read"),
            ("manage", "first", "permissions:manage"),
        ] {
            db.execute("INSERT INTO api_keys(id,app_id,name,prefix,hash,scopes,created_at) VALUES(?,?,'fixture','test',?,?,0)",
                params![key,app,credentials::digest(key),scope]).unwrap();
        }
        for (raw, uid, app) in [
            ("owner-cookie", "owner", "console"),
            ("admin-cookie", admin.as_str(), "console"),
            ("first-token", "member", "first"),
            ("second-token", "member", "second"),
            ("admin-app", admin.as_str(), "first"),
            ("admin-other", admin.as_str(), "second"),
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
    async fn check(&self, key: &str, token: &str, status: u16) -> Value {
        self.request(
            "GET",
            "/v1/permissions/orders.approve",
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
async fn policies_are_scoped_versioned_and_evaluated_with_current_credentials() {
    let f = Fixture::new();
    let owner = &[("cookie", "auth_session=owner-cookie")];
    let admin = &[("cookie", "auth_session=admin-cookie")];
    let config = "/api/applications/first/permissions";
    let policy =
        json!({"expected_revision":0,"rules":[{"permission":"orders.approve","roles":["user"]}]});
    assert_eq!(
        f.request("GET", config, admin, Value::Null, 200).await,
        json!({"revision":0,"custom_roles":[],"rules":[]})
    );
    f.check("key-one", "first-token", 403).await;
    f.request(
        "PUT",
        "/api/applications/second/permissions",
        owner,
        policy.clone(),
        403,
    )
    .await;
    f.request(
        "PUT",
        config,
        &[("authorization", "Bearer first-token")],
        policy.clone(),
        401,
    )
    .await;
    f.request(
        "PUT",
        config,
        admin,
        json!({"expected_revision":0,"rules":[{"permission":"orders.approve","roles":["root"]}]}),
        400,
    )
    .await;
    let saved = f.request("PUT", config, admin, policy.clone(), 200).await;
    assert_eq!(saved["revision"], 1);
    f.request("PUT", config, admin, policy, 409).await;
    assert_eq!(
        f.check("key-one", "first-token", 200).await,
        json!({"allowed":true,"app_id":"first","user_id":"member","permission":"orders.approve"})
    );
    f.check("key-two", "second-token", 403).await;
    f.check("key-two", "first-token", 401).await;
    f.check("key-one", "owner-cookie", 401).await;
    f.check("old", "first-token", 403).await;
    f.request(
        "GET",
        "/v1/permissions/orders.approve",
        &[("x-api-key", "key-one")],
        Value::Null,
        401,
    )
    .await;
    f.request(
        "PATCH",
        "/api/admin/users/member",
        admin,
        json!({"role":"developer","disabled":false}),
        200,
    )
    .await;
    f.check("key-one", "first-token", 403).await;
    f.request("PUT",config,admin,json!({"expected_revision":1,"rules":[{"permission":"orders.approve","roles":["developer"]}]}),200).await;
    f.check("key-one", "first-token", 200).await;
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
    f.check("key-one", "first-token", 401).await;
    f.request(
        "PUT",
        config,
        admin,
        json!({"expected_revision":2,"rules":[]}),
        200,
    )
    .await;
}

#[tokio::test]
async fn app_roles_management_and_revocation() {
    let f = Fixture::new();
    let manage = &[
        ("x-api-key", "manage"),
        ("authorization", "Bearer admin-app"),
    ];
    let policy = "/v1/applications/first/permissions";
    let member = "/v1/applications/first/members/member/roles";
    let admin = &[("cookie", "auth_session=admin-cookie")];
    let owner = &[("cookie", "auth_session=owner-cookie")];
    let rules = |rev| {
        json!({"expected_revision":rev,"custom_roles":["reviewer","editor"],
        "rules":[{"permission":"orders.approve","roles":["reviewer"]},{"permission":"orders.edit","roles":["editor"]},{"permission":"orders.delete","roles":[]}]})
    };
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
    f.request(
        "POST",
        "/api/keys",
        owner,
        json!({"name":"elevated","app_id":"first","scopes":["permissions:manage"]}),
        403,
    )
    .await;
    f.request("GET", policy, &[("x-api-key", "manage")], Value::Null, 401)
        .await;
    f.request(
        "PUT",
        policy,
        &[
            ("x-api-key", "manage"),
            ("authorization", "Bearer first-token"),
        ],
        rules(0),
        403,
    )
    .await;
    f.request(
        "PUT",
        policy,
        &[
            ("x-api-key", "key-one"),
            ("authorization", "Bearer admin-app"),
        ],
        rules(0),
        403,
    )
    .await;
    f.request(
        "PUT",
        policy,
        &[
            ("x-api-key", "manage"),
            ("authorization", "Bearer admin-other"),
        ],
        rules(0),
        401,
    )
    .await;
    f.request(
        "PUT",
        "/v1/applications/second/permissions",
        manage,
        rules(0),
        403,
    )
    .await;
    f.request("PUT", policy, manage, rules(0), 200).await;
    f.check("key-one", "admin-app", 200).await;
    f.check("key-one", "first-token", 403).await;
    let assign = json!({"expected_revision":0,"policy_revision":1,"roles":["editor","reviewer"]});
    f.request(
        "PUT",
        member,
        manage,
        json!({"expected_revision":0,"policy_revision":1,"roles":["admin"]}),
        400,
    )
    .await;
    let result = f.request("PUT", member, manage, assign.clone(), 200).await;
    assert_eq!(
        result["permissions"],
        json!(["orders.approve", "orders.edit"])
    );
    f.request("PUT", member, manage, assign, 409).await;
    let assigned = f
        .request(
            "GET",
            "/v1/applications/first/members?page=1",
            manage,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(assigned["items"][0]["id"], "member");
    let other = f
        .request(
            "GET",
            "/api/applications/second/members",
            admin,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(other["items"], json!([]));
    f.check("key-one", "first-token", 200).await;
    f.request(
        "PUT",
        "/api/applications/second/permissions",
        admin,
        rules(0),
        200,
    )
    .await;
    f.check("key-two", "second-token", 403).await;
    f.request(
        "GET",
        "/v1/session/permissions",
        &[
            ("x-api-key", "key-one"),
            ("authorization", "Bearer first-token"),
        ],
        Value::Null,
        200,
    )
    .await;
    f.request(
        "PUT",
        policy,
        manage,
        json!({"expected_revision":1,"custom_roles":[],"rules":[]}),
        200,
    )
    .await;
    f.request("PUT", policy, manage, rules(2), 200).await;
    f.check("key-one", "first-token", 403).await;
    f.request(
        "PUT",
        member,
        manage,
        json!({"expected_revision":2,"policy_revision":1,"roles":["reviewer"]}),
        409,
    )
    .await;
    assert_eq!(
        f.request("GET", member, manage, Value::Null, 200).await["roles"],
        json!([])
    );
    f.request("POST", "/v1/auth/logout", manage, Value::Null, 200)
        .await;
    f.request("PUT", policy, manage, rules(3), 401).await;
}

#[test]
fn legacy_policy_keeps_its_rules_and_revision() {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL)")
        .unwrap();
    let tx = db.transaction().unwrap();
    tx.execute(
        "INSERT INTO settings VALUES('permissions.old',?)",
        [r#"{"revision":8,"rules":[{"permission":"orders.read","roles":["developer"]}]}"#],
    )
    .unwrap();
    let policy = load(&tx, "old").ok().unwrap();
    assert_eq!(policy.revision, 8);
    assert!(policy.custom_roles.is_empty());
    assert!(allows(
        &policy.rules[0],
        "developer",
        &Membership::default()
    ));
    assert!(!allows(&policy.rules[0], "user", &Membership::default()));
}
