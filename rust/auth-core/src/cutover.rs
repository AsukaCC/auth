//! Offline data step. The caller must hold the host deployment lock and pin the
//! inspected target image. The volume lock additionally excludes a running Auth.
use super::{SCHEMA_VERSION, exclusive, load_key, migrate, version};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

fn durable_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("无父目录")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

fn checksum(file: &Path) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(file)?, &mut hash)?;
    Ok(hash.finalize().into())
}

fn backup_tree(src: &Path, dst: &Path) -> Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            fs::DirBuilder::new().mode(0o700).create(&to)?;
            backup_tree(&from, &to)?;
        } else {
            ensure!(ty.is_file(), "数据卷包含链接或特殊文件，未开始迁移");
            let mut out = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&to)?;
            io::copy(&mut File::open(&from)?, &mut out)?;
            out.sync_all()?;
            ensure!(checksum(&from)? == checksum(&to)?, "备份校验失败");
        }
    }
    File::open(dst)?.sync_all()?;
    Ok(())
}

/// Back up a stopped volume before the irreversible schema transition. Re-running
/// with the same image after interruption never replaces the original backup.
pub fn migrate_offline(volume: &Path, deployment: &Path, image: &str) -> Result<()> {
    migrate_target(volume, deployment, image, None)
}

/// The host must inspect both immutable images and establish that the replacement
/// is a strictly newer Rust release supporting the same schema before calling.
pub fn resume_forward(volume: &Path, deployment: &Path, previous: &str, image: &str) -> Result<()> {
    ensure!(previous != image, "替代镜像必须与原目标不同");
    migrate_target(volume, deployment, image, Some(previous))
}

fn migrate_target(
    volume: &Path,
    deployment: &Path,
    image: &str,
    previous: Option<&str>,
) -> Result<()> {
    ensure!(
        image.strip_prefix("sha256:").is_some_and(|s| s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))),
        "需要不可变镜像 ID"
    );
    let volume = volume.canonicalize()?;
    let root = deployment.canonicalize()?;
    ensure!(
        !root.starts_with(&volume)
            && !volume.starts_with(root.join("backups"))
            && !volume.starts_with(root.join(".deployment")),
        "备份与状态目录不能与数据目录重叠"
    );
    let _guard = exclusive(&volume)?;
    let key = load_key(&volume)?;
    let state = root.join(".deployment");
    let backups = root.join("backups");
    for d in [&state, &backups] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(d)?;
        ensure!(d.canonicalize()? == *d, "备份或状态目录不能是链接");
    }
    let journal = state.join("rust-cutover");
    let floor = state.join("schema-floor");
    if floor.try_exists()? {
        let n = fs::read_to_string(&floor)?.trim().parse::<i64>()?;
        ensure!((1..=SCHEMA_VERSION).contains(&n), "不支持现有结构保护版本");
        ensure!(
            n < SCHEMA_VERSION || journal.try_exists()?,
            "结构保护版本已升级但缺少迁移记录，不得重新接管"
        );
    }
    if journal.try_exists()? {
        let record = fs::read_to_string(&journal)?;
        let mut lines = record.lines();
        ensure!(
            lines.next() == Some(previous.unwrap_or(image)),
            "中断的迁移必须使用已记录的 Rust 镜像"
        );
        let b = lines.next().context("迁移记录缺少备份")?;
        ensure!(
            b.starts_with("rust-cutover-")
                && b.bytes().all(|v| v.is_ascii_alphanumeric() || v == b'-')
                && lines.next().is_none()
                && backups.join(b).join("auth.db").is_file()
                && backups.join(b).canonicalize()? == backups.join(b)
                && *load_key(&backups.join(b))? == *key,
            "迁移备份不可用"
        );
        if previous.is_some() {
            durable_write(&journal, format!("{image}\n{b}\n").as_bytes())?;
        }
    } else {
        ensure!(previous.is_none(), "缺少原始迁移记录，不能替换目标");
        let staging = tempfile::Builder::new()
            .prefix("rust-cutover-")
            .tempdir_in(&backups)?;
        backup_tree(&volume, staging.path())?;
        // SQLite may update WAL shared memory even for a read-only connection.
        // Rehearse on a disposable copy so the physical backup remains byte-exact.
        let check = tempfile::tempdir_in(&backups)?;
        backup_tree(staging.path(), check.path())?;
        let mut db = Connection::open_with_flags(
            check.path().join("auth.db"),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )?;
        ensure!(
            version(&db)? < SCHEMA_VERSION,
            "已经是 Rust 数据，不得重新接管"
        );
        migrate(&mut db, &key)?;
        drop(db);
        let backup = staging.keep();
        File::open(&backups)?.sync_all()?;
        let name = backup
            .file_name()
            .and_then(|s| s.to_str())
            .context("备份名无效")?;
        durable_write(&journal, format!("{image}\n{name}\n").as_bytes())?;
    }
    durable_write(&floor, format!("{SCHEMA_VERSION}\n").as_bytes())?;
    let mut db =
        Connection::open_with_flags(volume.join("auth.db"), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.execute_batch("PRAGMA synchronous=FULL;")?;
    migrate(&mut db, &key)?;
    db.close().map_err(|(_, err)| err)?;
    File::open(volume)?.sync_all()?;
    Ok(())
}
