use auth_core::{Bootstrap, SCHEMA_VERSION, Store, credentials, rehearse, stage_copy};
use rusqlite::{Connection, params};
use std::{fs, path::Path};
use tempfile::tempdir;

const BASE: &str = include_str!("../../../internal/auth/schema/base.sql");
const V2: &str = include_str!("../../../internal/auth/schema/v2.sql");
const V3: &str = include_str!("../../../internal/auth/schema/v3.sql");
const KEY: [u8; 32] = [13; 32];

fn legacy(dir: &Path, version: i64) -> Connection {
    let db = Connection::open(dir.join("auth.db")).unwrap();
    fs::write(dir.join("master.key"), KEY).unwrap();
    db.execute_batch(BASE).unwrap();
    db.execute("INSERT INTO users(id,email,name,password,created_at) VALUES('u','a@example.test','A','existing',100)",[]).unwrap();
    db.execute(
        "INSERT INTO audit VALUES('l','u','auth.login','console','local',100)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO sessions VALUES('s','u','console','digest','local','test',200,100,999)",
        [],
    )
    .unwrap();
    let mail = credentials::seal(&KEY, b"{\"enabled\":false}").unwrap();
    db.execute("INSERT INTO settings VALUES('mail',?)", [mail])
        .unwrap();
    if version >= 2 {
        db.execute_batch(V2).unwrap();
    }
    if version >= 3 {
        db.execute_batch(V3).unwrap();
    }
    db.pragma_update(None, "user_version", version).unwrap();
    db
}
fn v(db: &Connection) -> i64 {
    db.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}
fn bootstrap() -> Bootstrap<'static> {
    Bootstrap {
        email: "root@example.test",
        name: "Root",
        password: "test-valid-password",
    }
}

#[test]
fn all_legacy_generations_preserve_backfill_and_credentials() {
    for n in 0..=3 {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("go");
        fs::create_dir(&src).unwrap();
        let dest = tmp.path().join("rust");
        let old = legacy(&src, n);
        drop(old);
        assert_eq!(rehearse(&src).unwrap(), n);
        assert_eq!(stage_copy(&src, &dest).unwrap(), n);
        let source = Connection::open(src.join("auth.db")).unwrap();
        assert_eq!(v(&source), n);
        let st = Store::open(&dest, bootstrap()).unwrap();
        assert_eq!(v(&st.db), SCHEMA_VERSION);
        assert_eq!(
            st.db
                .query_row(
                    "SELECT logins,first_seen,last_seen FROM user_activity_daily",
                    [],
                    |r| Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?
                    ))
                )
                .unwrap(),
            (1, 100, 200)
        );
        assert_eq!(
            st.db
                .query_row("SELECT COUNT(*) FROM users WHERE role='admin'", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            0
        );
        assert_eq!(
            st.db
                .query_row("SELECT token_hash FROM sessions", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "digest"
        );
        assert_eq!(&*st.key, &KEY);
        assert!(Store::open(&dest, bootstrap()).is_err());
        assert!(Store::open(&src, bootstrap()).is_err());
        drop(st);
        assert_eq!(rehearse(&dest).unwrap(), SCHEMA_VERSION);
    }
}

#[test]
fn fail_closed_with_original_untouched() {
    let root = tempdir().unwrap();
    let src = root.path().join("old");
    fs::create_dir(&src).unwrap();
    let db = legacy(&src, 1);
    let dst = root.path().join("target");
    let key = src.join("master.key");
    fs::remove_file(&key).unwrap();
    assert!(stage_copy(&src, &dst).is_err());
    assert!(!key.exists());
    assert!(!dst.exists());
    fs::write(&key, [12; 32]).unwrap();
    assert!(stage_copy(&src, &dst).is_err());
    assert_eq!(v(&db), 1);
    assert!(!dst.exists());
    fs::write(&key, KEY).unwrap();
    db.pragma_update(None, "user_version", 9).unwrap();
    assert!(rehearse(&src).is_err());
    assert_eq!(v(&db), 9);
    db.pragma_update(None, "user_version", 1).unwrap();
    db.execute_batch("DROP TABLE audit").unwrap();
    assert!(stage_copy(&src, &dst).is_err());
    assert!(!dst.exists());
}

#[test]
fn bootstrap_is_single_use_and_requires_credentials() {
    let d = tempdir().unwrap();
    assert!(
        Store::open(
            d.path(),
            Bootstrap {
                password: "",
                ..bootstrap()
            }
        )
        .is_err()
    );
    let s = Store::open(d.path(), bootstrap()).unwrap();
    let pw: String =
        s.db.query_row("SELECT password FROM users", [], |r| r.get(0))
            .unwrap();
    assert!(credentials::password_matches(bootstrap().password, &pw));
    s.db.execute("UPDATE users SET role='user',disabled=1", [])
        .unwrap();
    drop(s);
    let s = Store::open(
        d.path(),
        Bootstrap {
            password: "",
            email: "",
            name: "",
        },
    )
    .unwrap();
    assert!(
        s.db.prepare("SELECT 1 FROM users WHERE role='user' AND disabled=1 AND password=?")
            .unwrap()
            .exists(params![pw])
            .unwrap()
    );
}

#[test]
fn offline_cutover_is_one_way_and_keeps_the_first_backup() {
    use auth_core::cutover::migrate_offline;
    let tmp = tempdir().unwrap();
    let volume = tmp.path().join("volume");
    fs::create_dir(&volume).unwrap();
    drop(legacy(&volume, 1));
    let image = format!("sha256:{}", "a".repeat(64));
    let root = tmp.path();
    fs::write(volume.join("master.key"), [21; 32]).unwrap();
    assert!(migrate_offline(&volume, root, &image).is_err());
    assert!(!root.join(".deployment/rust-cutover").exists());
    assert_eq!(v(&Connection::open(volume.join("auth.db")).unwrap()), 1);
    fs::write(volume.join("master.key"), KEY).unwrap();
    fs::write(volume.join("extra"), "previous").unwrap();
    migrate_offline(&volume, root, &image).unwrap();
    let journal = fs::read_to_string(root.join(".deployment/rust-cutover")).unwrap();
    let backup = root.join("backups").join(journal.lines().nth(1).unwrap());
    assert_eq!(
        fs::read_to_string(root.join(".deployment/schema-floor")).unwrap(),
        "4\n"
    );
    assert_eq!(v(&Connection::open(backup.join("auth.db")).unwrap()), 1);
    assert_eq!(v(&Connection::open(volume.join("auth.db")).unwrap()), 4);
    fs::write(volume.join("extra"), "changed").unwrap();
    assert!(migrate_offline(&volume, root, &format!("sha256:{}", "b".repeat(64))).is_err());
    migrate_offline(&volume, root, &image).unwrap();
    assert_eq!(
        fs::read_to_string(backup.join("extra")).unwrap(),
        "previous"
    );
    assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
    let replacement = format!("sha256:{}", "c".repeat(64));
    auth_core::cutover::resume_forward(&volume, root, &image, &replacement).unwrap();
    assert!(migrate_offline(&volume, root, &image).is_err());
    assert!(auth_core::cutover::resume_forward(&volume, root, &image, &replacement).is_err());
    migrate_offline(&volume, root, &replacement).unwrap();
    assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(backup.join("extra")).unwrap(),
        "previous"
    );
}
