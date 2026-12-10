mod files;
mod format;
#[cfg(test)]
mod tests;

use super::*;
use crate::{
    attachments::{AttachmentMetadata, AttachmentStore},
    database, security,
    storage::{LocalStorage, StorageSession},
    RecoveryState,
};
use format::{Decoder, Encoder, Protection};
use rusqlite::types::Value;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Seek, Write},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, TryLockError},
};
use tempfile::{NamedTempFile, TempDir};
use zeroize::Zeroizing;

const BAD: &str = "备份无法通过验证。请检查密码、备份来源和文件完整性。";
const DISK: &str = "无法读写本地备份。请检查磁盘空间、数据目录和文件权限。";
const BACKUP_BUSY: &str = "正在处理另一项备份或恢复，请完成后重试。";
const FILE_SIZE: i64 = 32 * 1024 * 1024 + 34;
const MANIFEST: usize = 64;
const FORMAT: i64 = 1;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Details {
    schema: i64,
    created: i64,
    database_bytes: u64,
    attachments: u64,
    protection: &'static str,
    emergency: bool,
}

fn io(_: std::io::Error) -> String {
    DISK.into()
}
fn unreadable(_: std::io::Error) -> String {
    BAD.into()
}

fn db_file(data: &Path) -> PathBuf {
    data.join("database/village.db")
}

fn ordered_files(
    conn: &Connection,
    mut each: impl FnMut(AttachmentMetadata) -> Result<()>,
) -> Result<()> {
    let mut statement=conn.prepare(
        "SELECT id,byte_size,encrypted_byte_size,sha256,encrypted_sha256 FROM attachments ORDER BY id"
    ).map_err(db)?;
    let mut rows = statement.query([]).map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        let id: String = row.get(0).map_err(db)?;
        let id = Uuid::parse_str(&id).map_err(|_| BAD.to_string())?;
        let size: i64 = row.get(2).map_err(db)?;
        let clear: i64 = row.get(1).map_err(db)?;
        if !(34..=FILE_SIZE).contains(&size) || clear != size - 34 {
            return Err(BAD.into());
        }
        each(AttachmentMetadata {
            id,
            byte_size: clear as usize,
            encrypted_byte_size: size as usize,
            sha256: row.get(3).map_err(db)?,
            encrypted_sha256: row.get(4).map_err(db)?,
        })?;
    }
    Ok(())
}

fn count_files(conn: &Connection) -> Result<u64> {
    conn.query_row("SELECT count(*) FROM attachments", [], |row| {
        row.get::<_, i64>(0)
    })
    .map(|count| count as u64)
    .map_err(db)
}

fn package_hash(path: &Path) -> Result<[u8; 32]> {
    hash_reader(files::regular(path).map_err(io)?)
}

fn hash_reader(input: impl std::io::Read) -> Result<[u8; 32]> {
    let mut reader = BufReader::new(input);
    let mut sha = Sha256::new();
    std::io::copy(&mut reader, &mut sha).map_err(io)?;
    Ok(sha.finalize().into())
}

fn key_for(root: &Path, protection: Protection, create: bool) -> Result<Option<security::Secret>> {
    if protection == Protection::Device {
        format::device_key(root, create)
            .map(Some)
            .map_err(|_| "当前 Windows 用户无法解锁本机备份密钥。".into())
    } else {
        Ok(None)
    }
}

struct Source<'a> {
    root: &'a Path,
    data: &'a Path,
    master: &'a security::Secret,
    attachments: &'a AttachmentStore,
}

fn snapshot_header(
    source: &Source<'_>,
    conn: &Connection,
) -> Result<(File, Zeroizing<[u8; MANIFEST]>, u64, i64)> {
    // All application mutations, including writes to the attachment store, acquire this connection
    // mutex. The process session lock prevents a second app instance for the same data root.
    if !conn.is_autocommit() {
        return Err("有未提交事务，请稍后备份。".into());
    }
    let checkpoint: (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(db)?;
    if checkpoint.0 != 0 || checkpoint.1 > 0 {
        return Err("本地数据库仍有待写数据，请稍后备份。".into());
    }
    let file = files::regular(&db_file(source.data)).map_err(io)?;
    let mut manifest = Zeroizing::new([0u8; MANIFEST]);
    let schema = database::schema_version(conn).map_err(db)?;
    manifest[..8].copy_from_slice(&schema.to_le_bytes());
    let created: i64 = conn
        .query_row("SELECT unixepoch('now')", [], |r| r.get(0))
        .map_err(db)?;
    manifest[8..16].copy_from_slice(&created.to_le_bytes());
    let size = file.metadata().map_err(io)?.len();
    manifest[16..24].copy_from_slice(&size.to_le_bytes());
    let attachments = if schema == 1 { 0 } else { count_files(conn)? };
    manifest[24..32].copy_from_slice(&attachments.to_le_bytes());
    manifest[32..].copy_from_slice(source.master.as_ref());
    Ok((file, manifest, size, schema))
}

fn package_writer<'a>(
    root: &Path,
    staging: &'a mut NamedTempFile,
    protection: Protection,
    password: &str,
) -> Result<Encoder<BufWriter<&'a mut File>>> {
    let device = key_for(root, protection, true)?;
    Encoder::new(
        BufWriter::new(staging.as_file_mut()),
        protection,
        device.as_ref(),
        password,
    )
    .map_err(io)
}
// Only the short checkpoint/capture phase reads the live database. The copy is
// still SQLCipher ciphertext. The attachment handles pin the committed ciphertext
// selected at that same point in time until it has been sealed into the package.
struct CapturedBackup {
    database: File,
    manifest: Zeroizing<[u8; MANIFEST]>,
    attachments: Vec<(File, u64)>,
}

fn capture_backup(store: &LocalStorage, conn: &Connection) -> Result<CapturedBackup> {
    let source = Source {
        root: &store.root,
        data: &store.data,
        master: &store.master,
        attachments: &store.attachments,
    };
    let (mut live, manifest, size, schema) = snapshot_header(&source, conn)?;
    let mut database = tempfile::tempfile_in(store.root.join("temp")).map_err(io)?;
    if std::io::copy(&mut live, &mut database).map_err(io)? != size {
        return Err(BAD.into());
    }
    database.rewind().map_err(io)?;
    let mut attachments = Vec::new();
    if schema >= 2 {
        ordered_files(conn, |info| {
            let file = files::locked(&store.attachments.path(info.id))
                .map_err(|_| "存在缺失或不可读取的归档附件，未生成备份。".to_string())?;
            attachments.push((file, info.encrypted_byte_size as u64));
            Ok(())
        })?;
    }
    Ok(CapturedBackup {
        database,
        manifest,
        attachments,
    })
}

fn seal_captured(
    root: &Path,
    capture: CapturedBackup,
    password: Option<&str>,
    protection: Protection,
) -> Result<NamedTempFile> {
    let mut staging = NamedTempFile::new_in(root.join("backups")).map_err(io)?;
    let size = capture.database.metadata().map_err(io)?.len();
    let mut writer = package_writer(root, &mut staging, protection, password.unwrap_or(""))?;
    writer.frame(capture.manifest.as_ref()).map_err(io)?;
    writer.file(capture.database, size).map_err(io)?;
    for (file, size) in capture.attachments {
        writer.file(file, size).map_err(io)?;
    }
    writer.finish().map_err(io)?;
    staging.as_file().sync_all().map_err(io)?;
    Ok(staging)
}

fn pack(
    source: Source<'_>,
    conn: &Connection,
    staging: &mut NamedTempFile,
    protection: Protection,
    password: &str,
) -> Result<()> {
    let (file, manifest, size, schema) = snapshot_header(&source, conn)?;
    let mut writer = package_writer(source.root, staging, protection, password)?;
    writer.frame(manifest.as_ref()).map_err(io)?;
    writer.file(file, size).map_err(io)?;
    if schema >= 2 {
        ordered_files(conn, |info| {
            let file = files::regular(&source.attachments.path(info.id))
                .map_err(|_| "存在缺失或不可读取的归档附件，未生成备份。".to_string())?;
            writer
                .file(file, info.encrypted_byte_size as u64)
                .map_err(io)
        })?;
    }
    writer.finish().map_err(io)?;
    staging.as_file().sync_all().map_err(io)
}

struct Staged {
    connection: Connection,
    folder: TempDir,
    details: Details,
}

fn stage(root: &Path, path: &Path, password: &str, reference: &Connection) -> Result<Staged> {
    stage_open(root, files::regular(path).map_err(io)?, password, reference)
}

fn stage_open(
    root: &Path,
    mut file: File,
    password: &str,
    reference: &Connection,
) -> Result<Staged> {
    let bytes = file.metadata().map_err(io)?.len();
    let protection = format::protection(&mut file).map_err(unreadable)?;
    file.rewind().map_err(io)?;
    let device = key_for(root, protection, false)?;
    let mut reader =
        Decoder::new(BufReader::new(file), device.as_ref(), password).map_err(unreadable)?;
    let clear = reader.frame(MANIFEST).map_err(unreadable)?;
    let details = Details {
        schema: i64::from_le_bytes(clear[..8].try_into().unwrap()),
        created: i64::from_le_bytes(clear[8..16].try_into().unwrap()),
        database_bytes: u64::from_le_bytes(clear[16..24].try_into().unwrap()),
        attachments: u64::from_le_bytes(clear[24..32].try_into().unwrap()),
        protection: protection.code(),
        emergency: false,
    };
    if details.database_bytes < 512
        || details.database_bytes >= bytes
        || details.attachments > bytes / 50
        || details.schema < 1
        || details.schema > database::supported_version()
    {
        return Err(BAD.into());
    }
    let master = format::secret(&clear[32..]).map_err(unreadable)?;
    drop(clear);
    let folder = tempfile::Builder::new()
        .prefix("backup-stage-")
        .tempdir_in(root.join("temp"))
        .map_err(io)?;
    fs::create_dir(folder.path().join("database")).map_err(io)?;
    fs::create_dir(folder.path().join("attachments")).map_err(io)?;
    let dbpath = db_file(folder.path());
    {
        let mut output = File::create_new(&dbpath).map_err(io)?;
        reader
            .file(&mut output, details.database_bytes)
            .map_err(unreadable)?;
        output.sync_all().map_err(io)?;
    }
    let key = security::derive(&master, b"sqlcipher");
    let (connection, _) =
        database::open_snapshot(&dbpath, &key, details.schema).map_err(|_| BAD.to_string())?;
    if database::schema_objects(&connection).map_err(db)?
        != database::schema_objects(reference).map_err(db)?
    {
        return Err("备份数据库结构与本应用不一致。".into());
    }
    if details.attachments != count_files(&connection)? {
        return Err(BAD.into());
    }
    let store = AttachmentStore::new(
        folder.path().join("attachments"),
        security::derive(&master, b"attachments"),
    );
    ordered_files(&connection, |info| {
        let mut out = File::create_new(store.path(info.id)).map_err(io)?;
        reader
            .file(&mut out, info.encrypted_byte_size as u64)
            .map_err(unreadable)?;
        out.sync_all().map_err(io)?;
        drop(out);
        store
            .load(&info)
            .map_err(|_| "备份中的归档附件完整性校验失败。".to_string())?;
        Ok(())
    })?;
    reader.finish().map_err(unreadable)?;
    let mut envelope = File::create_new(folder.path().join("database/master.dpapi")).map_err(io)?;
    envelope
        .write_all(&security::protect(&master).map_err(io)?)
        .map_err(io)?;
    envelope.sync_all().map_err(io)?;
    Ok(Staged {
        folder,
        connection,
        details,
    })
}

/// Keep these snapshots outside automatic retention. This does not write
/// backup history to the live database (schema v1 has no backup_history).
pub(crate) fn protect_upgrade(
    root: &Path,
    data: &Path,
    master: &security::Secret,
    conn: &Connection,
    schema: i64,
) -> Result<PathBuf> {
    let directory = root.join("backups/pre-upgrade");
    fs::create_dir_all(&directory).map_err(io)?;
    let attachments = AttachmentStore::new(
        data.join("attachments"),
        security::derive(master, b"attachments"),
    );
    let mut staging = NamedTempFile::new_in(&directory).map_err(io)?;
    pack(
        Source {
            root,
            data,
            master,
            attachments: &attachments,
        },
        conn,
        &mut staging,
        Protection::Device,
        "",
    )?;
    let reference = database::schema_reference().map_err(|_| BAD.to_string())?;
    let checked = stage(root, staging.path(), "", &reference)?;
    if checked.details.schema != schema {
        return Err(BAD.into());
    }
    drop(checked);
    let path = directory.join(format!("schema-{schema}-{}.vmbackup", id()));
    files::publish_durable(staging, &path, false)?;
    Ok(path)
}

fn safe_name(value: &str) -> bool {
    value
        .strip_suffix(".vmbackup")
        .is_some_and(|stem| Uuid::parse_str(stem).is_ok_and(|id| id.to_string() == stem))
}

type Registered = (String, i64, [u8; 32]);

fn registered(conn: &Connection, key: &str) -> Result<Registered> {
    conn.query_row(
        "SELECT file_name,byte_size,sha256 FROM backup_history WHERE id=?1 AND status='verified'",
        [key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .map_err(|_| "该备份记录不可用。".to_string())
}

fn registered_path(store: &LocalStorage, key: &str, name: &str) -> Result<PathBuf> {
    if !safe_name(name) || name.strip_suffix(".vmbackup") != Some(key) {
        return Err(BAD.into());
    }
    Ok(store.root.join("backups").join(name))
}

#[cfg(test)]
fn local_backup(store: &LocalStorage, conn: &Connection, key: &str) -> Result<PathBuf> {
    registered_path(store, key, &registered(conn, key)?.0)
}

fn matching_file(path: &Path, size: i64, hash: [u8; 32]) -> Result<Option<File>> {
    Ok(match files::locked(path) {
        Ok(mut file) => {
            if file.metadata().map_err(io)?.len() == size as u64 && hash_reader(&mut file)? == hash
            {
                file.rewind().map_err(io)?;
                Some(file)
            } else {
                None
            }
        }
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
            ) =>
        {
            None
        }
        Err(error) => return Err(io(error)),
    })
}

fn checked_file(
    conn: &Connection,
    key: &str,
    path: &Path,
    size: i64,
    hash: [u8; 32],
) -> Result<Option<File>> {
    let found = matching_file(path, size, hash)?;
    if found.is_none() {
        conn.execute("UPDATE backup_history SET status='failed',result_code='invalid_backup' WHERE id=?1 AND status='verified'",[key]).map_err(db)?;
    }
    Ok(found)
}

fn open_registered(store: &LocalStorage, conn: &Connection, key: &str) -> Result<File> {
    let (name, size, hash) = registered(conn, key)?;
    let path = registered_path(store, key, &name)?;
    checked_file(conn, key, &path, size, hash)?.ok_or_else(|| BAD.to_string())
}

struct RetentionEntry {
    key: String,
    name: String,
    size: i64,
    hash: [u8; 32],
}

#[derive(Default)]
struct RetentionPlan {
    retained: Vec<File>,
    expired: Vec<(RetentionEntry, PathBuf, File)>,
    invalid: Vec<RetentionEntry>,
}

fn retention_entries(conn: &Connection, new: &str) -> Result<Vec<RetentionEntry>> {
    let mut prepared = conn
        .prepare(
            "SELECT id,file_name,byte_size,sha256 FROM backup_history WHERE status='verified'
        ORDER BY (id=?1) DESC,started_at DESC, id DESC",
        )
        .map_err(db)?;
    let rows = prepared
        .query_map([new], |r| {
            Ok(RetentionEntry {
                key: r.get(0)?,
                name: r.get(1)?,
                size: r.get(2)?,
                hash: r.get(3)?,
            })
        })
        .map_err(db)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
}

// No live database connection: hashing scales with attachment bytes and retained versions.
fn plan_retention(
    store: &LocalStorage,
    retention: u16,
    entries: Vec<RetentionEntry>,
) -> Result<RetentionPlan> {
    let mut plan = RetentionPlan::default();
    for entry in entries {
        let path = registered_path(store, &entry.key, &entry.name)?;
        match matching_file(&path, entry.size, entry.hash)? {
            Some(file) if plan.retained.len() < usize::from(retention) => plan.retained.push(file),
            Some(file) => plan.expired.push((entry, path, file)),
            None => plan.invalid.push(entry),
        }
    }
    Ok(plan)
}

// backup_job excludes backup publication and restore throughout; apply only the exact
// history entries we checked. Retained handles stay open while old copies are removed.
fn apply_retention(conn: &Connection, plan: RetentionPlan) -> Result<()> {
    for entry in plan.invalid {
        conn.execute(
            "UPDATE backup_history SET status='failed',result_code='invalid_backup'
            WHERE id=?1 AND file_name=?2 AND byte_size=?3 AND sha256=?4 AND status='verified'",
            params![entry.key, entry.name, entry.size, entry.hash],
        )
        .map_err(db)?;
    }
    for (entry, path, file) in plan.expired {
        let unchanged: bool = conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM backup_history WHERE id=?1 AND file_name=?2
            AND byte_size=?3 AND sha256=?4 AND status='verified')",
                params![entry.key, entry.name, entry.size, entry.hash],
                |row| row.get(0),
            )
            .map_err(db)?;
        if unchanged {
            // The verification handle prevents writes/deletes until this point.
            drop(file);
            fs::remove_file(path).map_err(io)?;
            conn.execute(
                "UPDATE backup_history SET status='removed',result_code='retention' WHERE id=?1",
                [&entry.key],
            )
            .map_err(db)?;
        }
    }
    Ok(())
}

#[cfg(test)]
fn prune(store: &LocalStorage, conn: &Connection, retention: u16, new: &str) -> Result<()> {
    apply_retention(
        conn,
        plan_retention(store, retention, retention_entries(conn, new)?)?,
    )
}

fn prune_live(state: &DatabaseState, store: &LocalStorage, new: &str) -> Result<()> {
    let (retention, entries) = access(state, |_, conn| {
        Ok((
            configuration::settings(conn)?.retention,
            retention_entries(conn, new)?,
        ))
    })?;
    let plan = plan_retention(store, retention, entries)?;
    access(state, |_, conn| {
        // Do not delete against a retention limit changed while the scan was in flight.
        if configuration::settings(conn)?.retention == retention {
            apply_retention(conn, plan)?;
        }
        Ok(())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupResult {
    id: String,
    verified: Details,
    retention_warning: bool,
}

struct PackedBackup {
    key: String,
    filename: String,
    schema: i64,
    staging: NamedTempFile,
}

struct VerifiedBackup {
    details: Details,
    size: i64,
    hash: [u8; 32],
}

fn mark_failed(conn: &Connection, key: &str) {
    let _ = conn.execute(
        &format!(
            "UPDATE backup_history SET status='failed',finished_at=max(started_at,{NOW}),
                   result_code='backup_failed' WHERE id=?1 AND status='pending'"
        ),
        [key],
    );
    let _ = audit(conn, "backup", "backup", "failure", Some("backup_failed"));
}

fn begin_backup(
    conn: &Connection,
    mode: &str,
    password: Option<&str>,
) -> Result<(String, String, i64, Protection)> {
    let protection = if let Some(password) = password {
        if !format::password_valid(password) {
            return Err("便携备份密码至少 12 个字符，且不能全为空白。".into());
        }
        Protection::Password
    } else {
        Protection::Device
    };
    let key = id();
    let filename = format!("{key}.vmbackup");
    let schema = database::schema_version(conn).map_err(db)?;
    conn.execute(
        "INSERT INTO backup_history(id,file_name,mode,protection,schema_version,format_version)
        VALUES(?1,?2,?3,?4,?5,?6)",
        params![key, filename, mode, protection.code(), schema, FORMAT],
    )
    .map_err(db)?;
    Ok((key, filename, schema, protection))
}

fn prepare_backup(
    store: &LocalStorage,
    conn: &Connection,
    mode: &str,
    password: Option<&str>,
) -> Result<PackedBackup> {
    let (key, filename, schema, protection) = begin_backup(conn, mode, password)?;
    let outcome: Result<NamedTempFile> = (|| {
        let mut staging = NamedTempFile::new_in(store.root.join("backups")).map_err(io)?;
        pack(
            Source {
                root: &store.root,
                data: &store.data,
                master: &store.master,
                attachments: &store.attachments,
            },
            conn,
            &mut staging,
            protection,
            password.unwrap_or(""),
        )?;
        Ok(staging)
    })();
    match outcome {
        Ok(staging) => Ok(PackedBackup {
            key,
            filename,
            schema,
            staging,
        }),
        Err(failure) => {
            mark_failed(conn, &key);
            Err(failure)
        }
    }
}

fn verify_backup(
    root: &Path,
    packed: &PackedBackup,
    password: Option<&str>,
    reference: &Connection,
) -> Result<VerifiedBackup> {
    let details = stage(
        root,
        packed.staging.path(),
        password.unwrap_or(""),
        reference,
    )?
    .details;
    if details.schema != packed.schema {
        return Err(BAD.into());
    }
    let size = i64::try_from(packed.staging.as_file().metadata().map_err(io)?.len())
        .map_err(|_| DISK.to_string())?;
    let hash = package_hash(packed.staging.path())?;
    Ok(VerifiedBackup {
        details,
        size,
        hash,
    })
}

fn finish_backup(
    store: &LocalStorage,
    conn: &Connection,
    mode: &str,
    packed: PackedBackup,
    verified: VerifiedBackup,
) -> Result<BackupResult> {
    let PackedBackup {
        key,
        filename,
        staging,
        ..
    } = packed;
    let outcome = (|| {
        files::publish_durable(staging, &store.root.join("backups").join(&filename), false)?;
        let tx = conn.unchecked_transaction().map_err(db)?;
        let updated = tx
            .execute(
                &format!(
                    "UPDATE backup_history SET status='verified',byte_size=?2,sha256=?3,
                 verified_at={NOW},finished_at=max(started_at,{NOW}),result_code=NULL
                 WHERE id=?1 AND status='pending'"
                ),
                params![key, verified.size, verified.hash],
            )
            .map_err(db)?;
        if updated != 1 {
            return Err(DISK.into());
        }
        audit(&tx, "backup", "backup", "success", Some(mode))?;
        tx.commit().map_err(db)?;
        Ok(BackupResult {
            id: key.clone(),
            verified: verified.details,
            retention_warning: false,
        })
    })();
    if outcome.is_err() {
        mark_failed(conn, &key);
    }
    outcome
}

// Restore keeps its full pre-restore protection in the exclusive live session.
fn create(
    store: &LocalStorage,
    conn: &Connection,
    mode: &str,
    password: Option<&str>,
    #[cfg(test)] retain: bool,
) -> Result<BackupResult> {
    let packed = prepare_backup(store, conn, mode, password)?;
    match verify_backup(&store.root, &packed, password, conn) {
        Ok(verified) => {
            let result = finish_backup(store, conn, mode, packed, verified)?;
            #[cfg(test)]
            let result = if retain {
                let retention_warning = configuration::settings(conn)
                    .and_then(|settings| prune(store, conn, settings.retention, &result.id))
                    .is_err();
                if retention_warning {
                    log_retention_warning(conn);
                }
                BackupResult {
                    retention_warning,
                    ..result
                }
            } else {
                result
            };
            Ok(result)
        }
        Err(failure) => {
            mark_failed(conn, &packed.key);
            Err(failure)
        }
    }
}

fn verify_packed_backup(
    root: &Path,
    packed: &PackedBackup,
    password: Option<&str>,
) -> Result<VerifiedBackup> {
    let reference = database::schema_reference().map_err(|_| BAD.to_string())?;
    verify_backup(root, packed, password, &reference)
}

fn log_retention_warning(conn: &Connection) {
    let _ = audit(conn, "backup", "prune", "failure", Some("retention_io"));
}

// Call with backup_job held. Business writes may resume after the encrypted
// snapshot is captured. Sealing, hashing and validation use independent files.
fn create_live(
    state: &DatabaseState,
    store: &LocalStorage,
    mode: &str,
    password: Option<&str>,
) -> Result<BackupResult> {
    let (key, filename, schema, protection, captured) = access(state, |store, conn| {
        let (key, filename, schema, protection) = begin_backup(conn, mode, password)?;
        match capture_backup(store, conn) {
            Ok(captured) => Ok((key, filename, schema, protection, captured)),
            Err(failure) => {
                mark_failed(conn, &key);
                Err(failure)
            }
        }
    })?;

    let result = (|| {
        let staging = seal_captured(&store.root, captured, password, protection)?;
        let packed = PackedBackup {
            key: key.clone(),
            filename,
            schema,
            staging,
        };
        let verified = verify_packed_backup(&store.root, &packed, password)?;
        Ok((packed, verified))
    })();
    let mut outcome = access(state, |store, conn| match result {
        Ok((packed, verified)) => finish_backup(store, conn, mode, packed, verified),
        Err(failure) => {
            mark_failed(conn, &key);
            Err(failure)
        }
    })?;
    if prune_live(state, store, &key).is_err() {
        outcome.retention_warning = true;
        let _ = access(state, |_, conn| {
            log_retention_warning(conn);
            Ok(())
        });
    }
    Ok(outcome)
}

fn copy_history(from: &Connection, to: &Connection) -> Result<()> {
    // Backup files belong to the destination device; do not show source-device entries as local files.
    let mut statement = from
        .prepare("SELECT * FROM backup_history ORDER BY id")
        .map_err(db)?;
    let tx = to.unchecked_transaction().map_err(db)?;
    tx.execute("DELETE FROM backup_history", []).map_err(db)?;
    let mut insert = tx
        .prepare(
            "INSERT INTO backup_history(id,file_name,mode,protection,schema_version,format_version,
        status,byte_size,sha256,started_at,finished_at,verified_at,result_code)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        )
        .map_err(db)?;
    let mut rows = statement.query([]).map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        let values = (0..13)
            .map(|i| row.get::<_, Value>(i))
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db)?;
        insert
            .execute(rusqlite::params_from_iter(values))
            .map_err(db)?;
    }
    drop(insert);
    audit(&tx, "backup", "restore", "success", None)?;
    tx.commit().map_err(db)
}

#[cfg(test)]
fn restore(
    store: &LocalStorage,
    conn: &Connection,
    path: &Path,
    password: &str,
) -> Result<Details> {
    restore_open(store, conn, files::locked(path).map_err(io)?, password)
}

fn restore_open(
    store: &LocalStorage,
    conn: &Connection,
    file: File,
    password: &str,
) -> Result<Details> {
    let restored = (|| {
        let candidate = stage_open(&store.root, file, password, conn)?;
        // Do not touch the live pointer unless a fresh device-bound protection backup was verified.
        create(
            store,
            conn,
            "before_restore",
            None,
            #[cfg(test)]
            false,
        )?;
        copy_history(conn, &candidate.connection)?;
        let details = publish_staged(&store.root, candidate)?;
        store.restore_pending.store(true, Ordering::Release);
        Ok(details)
    })();
    if restored.is_err() {
        let _ = audit(
            conn,
            "backup",
            "restore",
            "failure",
            Some("restore_rejected"),
        );
    }
    restored
}

fn publish_staged(root: &Path, candidate: Staged) -> Result<Details> {
    let Staged {
        folder,
        connection,
        details,
    } = candidate;
    connection.close().map_err(|_| DISK.to_string())?;
    let sets = root.join("data-sets");
    fs::create_dir_all(&sets).map_err(io)?;
    let next = id();
    let mut marker = NamedTempFile::new_in(root.join("config")).map_err(io)?;
    marker.write_all(next.as_bytes()).map_err(io)?;
    marker.as_file().sync_all().map_err(io)?;
    files::move_durable(folder.path(), &sets.join(&next), false)?;
    // The marker is the only change to the live selection. Leave the old database and attachments in place.
    files::publish_durable(marker, &root.join("config/active-set"), true)?;
    Ok(details)
}

fn emergency_recovery(
    session: &StorageSession,
    file: File,
    password: &str,
    apply: bool,
) -> Result<Details> {
    let mut pending = session
        .recovery_pending
        .lock()
        .map_err(|_| DISK.to_string())?;
    if *pending {
        return Err("恢复已通过验证。请重启软件以启用恢复的数据。".into());
    }
    let reference = database::schema_reference().map_err(|_| QUERY_ERROR.to_string())?;
    let mut candidate = stage_open(&session.root, file, password, &reference)?;
    if !apply {
        return Ok(candidate.details.clone());
    }
    audit(
        &candidate.connection,
        "backup",
        "restore",
        "success",
        Some("emergency_recovery"),
    )?;
    candidate.details.emergency = true;
    let details = publish_staged(&session.root, candidate)?;
    *pending = true;
    Ok(details)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryEntry {
    id: String,
    name: String,
    mode: String,
    protection: String,
    status: String,
    started: String,
    size: Option<i64>,
    verified: Option<String>,
    result: Option<String>,
}

#[tauri::command]
pub(crate) fn system_backups(
    state: tauri::State<'_, DatabaseState>,
    page: u32,
) -> Result<Vec<HistoryEntry>> {
    access(&state, |_, conn| {
        let mut stmt=conn.prepare("SELECT id,file_name,mode,protection,status,started_at,byte_size,verified_at,result_code
            FROM backup_history ORDER BY started_at DESC,id DESC LIMIT 26 OFFSET ?1").map_err(db)?;
        let rows = stmt
            .query_map([page.saturating_mul(25)], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    mode: r.get(2)?,
                    protection: r.get(3)?,
                    status: r.get(4)?,
                    started: r.get(5)?,
                    size: r.get(6)?,
                    verified: r.get(7)?,
                    result: r.get(8)?,
                })
            })
            .map_err(db)?;
        rows.collect::<rusqlite::Result<_>>().map_err(db)
    })
}

#[tauri::command]
pub(crate) async fn system_backup_now(
    app: AppHandle,
    password: Option<String>,
) -> Result<BackupResult> {
    let password = password.map(Zeroizing::new);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<DatabaseState>();
        let store = state
            .inner()
            .as_ref()
            .map_err(|_| "本地加密数据库不可用。")?;
        let _job = store.backup_job.try_lock().map_err(|_| BACKUP_BUSY)?;
        create_live(
            &state,
            store,
            "manual",
            password.as_ref().map(|pass| pass.as_str()),
        )
    })
    .await
    .map_err(|_| DISK.to_string())?
}

pub(crate) fn automatic(app: &AppHandle) {
    let state = app.state::<DatabaseState>();
    let Ok(store) = state.inner().as_ref() else {
        return;
    };
    let Ok(_guard) = store.backup_job.try_lock() else {
        return;
    };
    let Ok(failure) = store.automatic_backup_failure.lock() else {
        return;
    };
    if failure.is_some_and(|at| at.elapsed() < RETRY_DELAY) {
        return;
    }
    drop(failure);
    let outcome = access(&state, |_, conn| automatic_should_run(conn)).and_then(|due| {
        if due {
            create_live(&state, store, "automatic", None).map(|_| ())
        } else {
            Ok(())
        }
    });
    if let Ok(mut failure) = store.automatic_backup_failure.lock() {
        *failure = outcome.err().map(|_| std::time::Instant::now());
    }
}

pub(crate) fn cleanup(root: &Path) {
    let Ok(parent) = root.join("temp").canonicalize() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(suffix) = name.to_str().and_then(|n| n.strip_prefix("backup-stage-")) else {
            continue;
        };
        if suffix.len() != 6 || !suffix.bytes().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        use std::os::windows::fs::MetadataExt;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            continue;
        }
        if !metadata
            .modified()
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age.as_secs() >= 86400)
        {
            continue;
        }
        if path
            .canonicalize()
            .is_ok_and(|resolved| resolved.parent() == Some(parent.as_path()))
        {
            let _ = fs::remove_dir_all(path);
        }
    }
}

const RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(15 * 60);

pub(super) fn reconcile_interrupted(conn: &Connection) -> Result<()> {
    // At startup the session lock proves that there is no other backup in progress.
    // Never claim that a file without a committed history entry was verified.
    conn.execute(
        "UPDATE backup_history SET status='failed',finished_at=started_at,
         result_code='backup_interrupted' WHERE status='pending'",
        [],
    )
    .map_err(db)?;
    Ok(())
}

fn automatic_due(conn: &Connection, scheduled: &str, now: &str) -> Result<bool> {
    conn.query_row(
        "SELECT strftime('%H:%M',?2,'localtime')>=?1 AND NOT EXISTS(
          SELECT 1 FROM backup_history WHERE mode='automatic' AND (
            (status IN ('verified','removed') AND date(finished_at,'localtime')=date(?2,'localtime'))
            OR (status IN ('failed','pending') AND
                unixepoch(coalesce(finished_at,started_at)) > unixepoch(?2)-?3
                AND unixepoch(coalesce(finished_at,started_at)) <= unixepoch(?2))
          ))",
        params![scheduled, now, RETRY_DELAY.as_secs() as i64],
        |row| row.get(0),
    ).map_err(db)
}

fn automatic_warning(conn: &Connection) -> Result<bool> {
    conn.query_row(
        "SELECT coalesce((SELECT status='failed' FROM backup_history
         WHERE mode='automatic' ORDER BY started_at DESC, id DESC LIMIT 1),0)",
        [],
        |row| row.get(0),
    )
    .map_err(db)
}

#[tauri::command]
pub(crate) async fn system_backup_warning(app: AppHandle) -> Result<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            if !configuration::settings(conn)?.automatic {
                return Ok(false);
            }
            if store
                .automatic_backup_failure
                .lock()
                .map_err(|_| DISK)?
                .is_some()
            {
                return Ok(true);
            }
            automatic_warning(conn)
        })
    })
    .await
    .map_err(|_| DISK.to_string())?
}

fn automatic_should_run(conn: &Connection) -> Result<bool> {
    let settings = configuration::settings(conn)?;
    Ok(settings.automatic && automatic_due(conn, &settings.backup_time, "now")?)
}

#[cfg(test)]
fn automatic_check(store: &LocalStorage, conn: &Connection) -> Result<bool> {
    if !automatic_should_run(conn)? {
        return Ok(false);
    }
    create(store, conn, "automatic", None, true)?;
    Ok(true)
}

#[tauri::command]
pub(crate) fn system_restart(window: tauri::WebviewWindow) -> Result<()> {
    let state: tauri::State<'_, DatabaseState> = window.state();
    let normal = state
        .inner()
        .as_ref()
        .is_ok_and(|s| s.restore_pending.load(Ordering::Acquire));
    let session = window.state::<RecoveryState>();
    let emergency = session
        .inner()
        .as_ref()
        .is_some_and(|s| s.recovery_pending.lock().is_ok_and(|pending| *pending));
    if !normal && !emergency {
        return Err("没有待启用的恢复数据。".into());
    }
    window.app_handle().request_restart();
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Availability {
    mode: &'static str,
    backup_directory: Option<String>,
    message: Option<&'static str>,
}

#[tauri::command]
pub(crate) fn system_backup_availability(
    state: tauri::State<'_, DatabaseState>,
    session: tauri::State<'_, RecoveryState>,
) -> Availability {
    let mode = if state.inner().is_ok() {
        "normal"
    } else if session.inner().is_some() {
        "emergency"
    } else {
        "unavailable"
    };
    let backup_directory = session
        .inner()
        .as_ref()
        .map(|session| session.root.join("backups").to_string_lossy().into_owned());
    Availability {
        mode,
        backup_directory,
        message: state.inner().as_ref().err().copied(),
    }
}

#[derive(Default)]
pub(crate) struct PreparedRestore(std::sync::Mutex<Option<RestoreTicket>>);

struct RestoreTicket {
    id: String,
    file: File,
    started: std::time::Instant,
}

#[derive(Serialize)]
pub(crate) struct RestorePreview {
    ticket: String,
    details: Details,
}

#[tauri::command]
pub(crate) async fn system_backup_restore_preview(
    window: tauri::WebviewWindow,
    key: Option<String>,
    password: Option<String>,
    fixture: Option<PathBuf>,
) -> Result<Option<RestorePreview>> {
    let password = Zeroizing::new(password.unwrap_or_default());
    let dialog = files::Dialog::for_window(&window)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let selected = if key.is_none() {
            let Some(path) = dialog.choose(false, fixture)? else {
                return Ok(None);
            };
            Some(files::locked(&path).map_err(io)?)
        } else {
            None
        };
        let state = app.state::<DatabaseState>();
        let (mut file, details) = if state.inner().is_ok() {
            access(&state, |store, conn| {
                let file = match (key.as_deref(), selected) {
                    (Some(key), None) => open_registered(store, conn, key)?,
                    (None, Some(file)) => file,
                    _ => return Err("请选择一份备份。".into()),
                };
                let details =
                    stage_open(&store.root, file.try_clone().map_err(io)?, &password, conn)?
                        .details;
                Ok((file, details))
            })?
        } else {
            let session = app.state::<RecoveryState>();
            let session = session
                .inner()
                .as_ref()
                .ok_or("无法锁定数据目录。请关闭其他实例或检查目录权限。")?;
            let file = selected.ok_or("请通过文件窗口选择备份副本。")?;
            let details =
                emergency_recovery(session, file.try_clone().map_err(io)?, &password, false)?;
            (file, details)
        };
        file.rewind().map_err(io)?;
        let ticket = id();
        let guard = app.state::<PreparedRestore>();
        *guard.0.lock().map_err(|_| DISK.to_string())? = Some(RestoreTicket {
            id: ticket.clone(),
            file,
            started: std::time::Instant::now(),
        });
        Ok(Some(RestorePreview { ticket, details }))
    })
    .await
    .map_err(|_| DISK.to_string())?
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum RestoreApply {
    Busy,
    Restored { details: Details },
}

#[tauri::command]
pub(crate) async fn system_backup_restore_apply(
    app: tauri::AppHandle,
    ticket: String,
    password: Option<String>,
    confirmed: bool,
) -> Result<RestoreApply> {
    if !confirmed {
        return Err("请核对备份信息并确认恢复。".into());
    }
    let password = Zeroizing::new(password.unwrap_or_default());
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<DatabaseState>();
        // No live publication or premature consumption of the restore ticket during a backup.
        let _job = match state.inner().as_ref() {
            Ok(store) => match store.backup_job.try_lock() {
                Ok(job) => Some(job),
                Err(TryLockError::WouldBlock) => return Ok(RestoreApply::Busy),
                Err(TryLockError::Poisoned(_)) => return Err(DISK.into()),
            },
            Err(_) => None,
        };
        let guard = app.state::<PreparedRestore>();
        let file = {
            let mut stored = guard.0.lock().map_err(|_| DISK.to_string())?;
            if !stored
                .as_ref()
                .is_some_and(|entry| entry.id == ticket && entry.started.elapsed().as_secs() < 600)
            {
                if stored
                    .as_ref()
                    .is_some_and(|entry| entry.started.elapsed().as_secs() >= 600)
                {
                    stored.take();
                }
                return Err("备份预览已失效，请重新选择并校验。".into());
            }
            stored.take().expect("ticket checked").file
        };
        if state.inner().is_ok() {
            access(&state, |store, conn| {
                restore_open(store, conn, file, &password)
            })
        } else {
            let session = app.state::<RecoveryState>();
            let session = session
                .inner()
                .as_ref()
                .ok_or("无法锁定数据目录。请关闭其他实例或检查目录权限。")?;
            emergency_recovery(session, file, &password, true)
        }
        .map(|details| RestoreApply::Restored { details })
    })
    .await
    .map_err(|_| DISK.to_string())?
}

#[tauri::command]
pub(crate) fn system_backup_restore_release(
    state: tauri::State<'_, PreparedRestore>,
    ticket: String,
) -> Result<()> {
    let mut stored = state.0.lock().map_err(|_| DISK.to_string())?;
    if stored.as_ref().is_some_and(|entry| entry.id == ticket) {
        stored.take();
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn system_backup_file(
    window: tauri::WebviewWindow,
    key: Option<String>,
    password: Option<String>,
    apply: bool,
    confirmed: bool,
    fixture: Option<PathBuf>,
) -> Result<Option<Details>> {
    if apply && (!confirmed || !cfg!(feature = "p0-fixture")) {
        return Err("请先核对已校验的备份，再确认恢复。".into());
    }
    let password = Zeroizing::new(password.unwrap_or_default());
    let dialog = files::Dialog::for_window(&window)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let selected = if key.is_none() {
            let Some(path) = dialog.choose(false, fixture)? else {
                return Ok(None);
            };
            Some(path)
        } else {
            None
        };
        let state = app.state::<DatabaseState>();
        if state.inner().is_err() {
            let session = app.state::<RecoveryState>();
            let session = session
                .inner()
                .as_ref()
                .ok_or("无法锁定数据目录。请关闭其他实例或检查目录权限。")?;
            let path = selected.as_deref().ok_or("请通过文件窗口选择备份副本。")?;
            return emergency_recovery(session, files::locked(path).map_err(io)?, &password, apply)
                .map(Some);
        }
        let _job = if apply {
            let store = state.inner().as_ref().map_err(|_| DISK)?;
            Some(store.backup_job.try_lock().map_err(|_| BACKUP_BUSY)?)
        } else {
            None
        };
        access(&state, |store, conn| {
            let opened = match (key.as_deref(), selected.as_deref()) {
                (Some(key), None) => open_registered(store, conn, key),
                (None, Some(path)) => files::locked(path).map_err(io),
                _ => Err("请选择一份备份。".into()),
            };
            let file = opened.inspect_err(|_| {
                let _ = audit(
                    conn,
                    "backup",
                    if apply { "restore" } else { "verify" },
                    "failure",
                    Some("invalid_backup"),
                );
            })?;
            if apply {
                return restore_open(store, conn, file, &password).map(Some);
            }
            match stage_open(&store.root, file, &password, conn) {
                Ok(Staged { details, .. }) => {
                    if let Some(key) = key {
                        conn.execute(
                            &format!("UPDATE backup_history SET verified_at={NOW} WHERE id=?1"),
                            [key],
                        )
                        .map_err(db)?;
                    }
                    audit(conn, "backup", "verify", "success", None)?;
                    Ok(Some(details))
                }
                Err(failure) => {
                    let _ = audit(conn, "backup", "verify", "failure", Some("invalid_backup"));
                    Err(failure)
                }
            }
        })
    })
    .await
    .map_err(|_| DISK.to_string())?
}

#[tauri::command]
pub(crate) async fn system_backup_export(
    window: tauri::WebviewWindow,
    key: String,
    fixture: Option<PathBuf>,
) -> Result<bool> {
    let dialog = files::Dialog::for_window(&window)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(destination) = dialog.choose(true, fixture)? else {
            return Ok(false);
        };
        access(&app.state::<DatabaseState>(), |store, conn| {
            let source = open_registered(store, conn, &key).inspect_err(|_| {
                let _ = audit(conn, "backup", "export", "failure", Some("invalid_backup"));
            })?;
            files::export(source, &destination, &store.root)?;
            audit(conn, "backup", "export", "success", None)?;
            Ok(true)
        })
    })
    .await
    .map_err(|_| DISK.to_string())?
}

#[cfg(test)]
mod p7;
