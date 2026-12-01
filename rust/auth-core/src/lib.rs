//! Storage format shared by the Rust authentication service and migration rehearsal.
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use zeroize::Zeroizing;

pub mod credentials;
pub mod cutover;

pub const SCHEMA_VERSION: i64 = 4;
const BASE: &str = include_str!("../../../internal/auth/schema/base.sql");
const V2: &str = include_str!("../../../internal/auth/schema/v2.sql");
const V3: &str = include_str!("../../../internal/auth/schema/v3.sql");

fn exclusive(dir: &Path) -> Result<File> {
    use std::os::unix::fs::{MetadataExt, fchown};
    let path = dir.join(".instance.lock");
    let file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(f) => {
            let owner = dir.metadata()?;
            let created = f.metadata()?;
            if owner.uid() != created.uid() {
                fchown(&f, Some(owner.uid()), Some(owner.gid()))?;
            }
            f
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                path.symlink_metadata()?.file_type().is_file(),
                "数据目录锁不是普通文件"
            );
            OpenOptions::new().write(true).open(path)?
        }
        Err(e) => return Err(e.into()),
    };
    file.try_lock()
        .context("不能独占数据目录；请先停服或使用一致备份")?;
    Ok(file)
}

fn load_key(dir: &Path) -> Result<Zeroizing<[u8; 32]>> {
    let mut f =
        File::open(dir.join("master.key")).context("缺少原 master.key，不能迁移或重建主密钥")?;
    let mut key = Zeroizing::new([0; 32]);
    f.read_exact(key.as_mut()).context("master.key 长度错误")?;
    ensure!(f.read(&mut [0])? == 0, "master.key 长度错误");
    Ok(key)
}

fn version(db: &Connection) -> Result<i64> {
    let v = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    ensure!((0..=SCHEMA_VERSION).contains(&v), "不支持数据库结构 {v}");
    Ok(v)
}

// Only accept tables/constraints known to the old application. Never silently create
// missing legacy tables to make a truncated or unrelated database look current.
fn validate_structure(db: &Connection, v: i64) -> Result<()> {
    let reference = Connection::open_in_memory()?;
    reference.execute_batch(BASE)?;
    if v >= 2 {
        reference.execute_batch(V2)?;
    }
    if v >= 3 {
        reference.execute_batch(V3)?;
    }
    let mut stmt = reference.prepare("SELECT type,name,sql FROM sqlite_schema WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, name, sql): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let found: String = db
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE type=? AND name=?",
                [&kind, &name],
                |r| r.get(0),
            )
            .context("旧库结构不完整")?;
        ensure!(found == sql, "旧库表或索引定义与已知版本不符：{name}");
    }
    Ok(())
}

fn migrate(db: &mut Connection, key: &[u8; 32]) -> Result<i64> {
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let v = version(&tx)?;
    validate_structure(&tx, v)?;
    ensure!(
        tx.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
        "数据库完整性检查失败"
    );
    if v < 2 {
        tx.execute_batch(V2)?;
    }
    if v < 3 {
        tx.execute_batch(V3)?;
    }
    ensure!(
        !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "数据库外键不一致"
    );
    // Authenticate, but never log, export or re-encrypt stored secrets during migration.
    let mut encrypted = tx.prepare("SELECT totp FROM users WHERE totp<>'' UNION ALL SELECT pending_totp FROM users WHERE pending_totp<>'' UNION ALL SELECT value FROM settings WHERE key IN ('mail','oauth.google','oauth.github') UNION ALL SELECT payload FROM oauth_flows")?;
    let mut rows = encrypted.query([])?;
    while let Some(row) = rows.next()? {
        credentials::open(key, row.get_ref(0)?.as_str()?)?;
    }
    drop(rows);
    drop(encrypted);
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(v)
}

/// Run the real migration on a private SQLite backup; never mark the input as upgraded.
pub fn rehearse(directory: &Path) -> Result<i64> {
    let temp = tempfile::tempdir()?;
    copy_and_migrate(directory, temp.path())
}

/// Prepare an isolated runnable copy without replacing the original or any existing output.
/// The caller is responsible for treating the resulting directory like an unredacted backup.
pub fn stage_copy(directory: &Path, destination: &Path) -> Result<i64> {
    let destination = std::path::absolute(destination)?;
    let parent = destination
        .parent()
        .context("目标目录无效")?
        .canonicalize()?;
    ensure!(
        !parent.starts_with(directory.canonicalize()?),
        "副本不能放在原数据目录内"
    );
    ensure!(!destination.try_exists()?, "目标目录已存在，拒绝覆盖");
    let temp = tempfile::Builder::new()
        .prefix(".auth-stage-")
        .tempdir_in(&parent)?;
    let v = copy_and_migrate(directory, temp.path())?;
    File::open(temp.path().join("auth.db"))?.sync_all()?;
    File::open(temp.path())?.sync_all()?;
    // Reserve destination with mkdir (fails on an existing file, directory or symlink).
    // Only replace our own newly-created empty reservation; never remove a caller's data.
    fs::DirBuilder::new().mode(0o700).create(&destination)?;
    fs::rename(temp.path(), &destination)?;
    File::open(parent)?.sync_all()?;
    Ok(v)
}

fn copy_and_migrate(directory: &Path, output: &Path) -> Result<i64> {
    let _guard = exclusive(directory)?;
    let key = load_key(directory)?;
    let source =
        Connection::open_with_flags(directory.join("auth.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    version(&source)?;
    let path = output.join("auth.db");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    let mut copy = Connection::open(&path)?;
    rusqlite::backup::Backup::new(&source, &mut copy)?.run_to_completion(
        256,
        std::time::Duration::from_millis(1),
        None,
    )?;
    let v = migrate(&mut copy, &key)?;
    copy.close().map_err(|(_, e)| e)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(output.join("master.key"))?;
    file.write_all(key.as_slice())?;
    file.sync_all()?;
    Ok(v)
}

/// Rust server opens fresh or already-migrated directories. Opening an old directory
/// without the host cutover journal must not initiate an irreversible migration.
pub struct Store {
    pub db: Connection,
    pub key: Zeroizing<[u8; 32]>,
    // Struct fields drop in declaration order: release lock after SQLite closes.
    _guard: File,
}

pub struct Bootstrap<'a> {
    pub email: &'a str,
    pub name: &'a str,
    pub password: &'a str,
}

impl Store {
    pub fn open(directory: &Path, admin: Bootstrap<'_>) -> Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        let guard = exclusive(directory)?;
        let path = directory.join("auth.db");
        let existed = path.try_exists()?;
        if !existed {
            ensure!(
                !directory.join("auth.db-wal").try_exists()?
                    && !directory.join("auth.db-shm").try_exists()?,
                "发现残留数据库文件，拒绝初始化"
            );
        }
        let key = if existed || directory.join("master.key").try_exists()? {
            load_key(directory)?
        } else {
            let mut key = Zeroizing::new([0; 32]);
            use rand::RngCore;
            rand::rngs::OsRng.try_fill_bytes(key.as_mut())?;
            let mut f = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(directory.join("master.key"))?;
            f.write_all(key.as_slice())?;
            f.sync_all()?;
            File::open(directory)?.sync_all()?;
            key
        };
        if !existed {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)?;
        }
        let mut db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        if existed && version(&db)? != SCHEMA_VERSION {
            bail!("旧库须先由宿主机部署工具完成单向迁移");
        }
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA journal_mode=WAL;",
        )?;
        if !existed {
            let tx = db.transaction()?;
            tx.execute_batch(BASE)?;
            tx.execute_batch(V2)?;
            tx.execute_batch(V3)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        let tx = db.transaction()?;
        if !tx.prepare("SELECT 1 FROM users LIMIT 1")?.exists([])? {
            let email = admin.email.trim().to_lowercase();
            ensure!(
                email.len() <= 254
                    && email_address::EmailAddress::is_valid(&email)
                    && !email.contains(['<', '>']),
                "首次启动必须配置有效的 AUTH_ADMIN_EMAIL"
            );
            let name = match admin.name.trim() {
                "" => "管理员",
                n => n,
            };
            ensure!(name.len() <= 80, "AUTH_ADMIN_NAME 不能超过 80 字节");
            let hash = credentials::password_hash(admin.password)?;
            tx.execute("INSERT INTO users(id,email,name,password,role,created_at) VALUES(?,?,?,?,'admin',unixepoch())", rusqlite::params![credentials::id(),email,name,hash])?;
        }
        tx.commit()?;
        Ok(Self {
            db,
            key,
            _guard: guard,
        })
    }
}
