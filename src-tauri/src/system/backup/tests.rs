use super::*;

const RESIDENT: &str = "00000000-0000-4000-8000-000000000001";
const DATA: &[u8] = b"P6 synthetic-only confidential archive";
const PASSWORD: &str = "portable P6 synthetic key";

fn seed(store: &LocalStorage, conn: &Connection) -> AttachmentMetadata {
    conn.execute(
        "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P6-F1','P6 synthetic resident')",
        [RESIDENT],
    )
    .unwrap();
    let info = store.attachments.save(DATA).unwrap();
    let key = info.id.to_string();
    conn.execute("INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,byte_size,encrypted_byte_size,sha256,encrypted_sha256)
        VALUES(?1,'residents',?2,'synthetic.txt',?3,?4,?5,?6,?7)",
        params![key,RESIDENT,format!("{key}.vma"),info.byte_size as i64,info.encrypted_byte_size as i64,info.sha256,info.encrypted_sha256]).unwrap();
    let mut settings = configuration::Settings::default();
    settings.office = "Synthetic village".into();
    configuration::write(conn, settings).unwrap();
    info
}

#[test]
fn portable_backup_rewraps_keys_and_pre_restore_protection_survives_two_switches() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let source_store = LocalStorage::initialize(source.path()).unwrap();
    let source_conn = source_store.connection.lock().unwrap();
    let attachment = seed(&source_store, &source_conn);
    let portable = create(&source_store, &source_conn, "manual", Some(PASSWORD), true).unwrap();
    let portable_path = local_backup(&source_store, &source_conn, &portable.id).unwrap();
    let device = create(&source_store, &source_conn, "manual", None, true).unwrap();
    let device_path = local_backup(&source_store, &source_conn, &device.id).unwrap();
    assert_eq!(portable.verified.attachments, 1);
    let bytes = fs::read(&portable_path).unwrap();
    assert!(bytes.starts_with(b"VMBAK\x01"));
    assert!(!bytes.windows(DATA.len()).any(|window| window == DATA));
    assert!(!bytes
        .windows(32)
        .any(|window| window == source_store.master.as_ref()));

    let target_store = LocalStorage::initialize(target.path()).unwrap();
    let target_conn = target_store.connection.lock().unwrap();
    target_conn
        .execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P6-KEEP','current target')",
            ["00000000-0000-4000-8000-000000000002"],
        )
        .unwrap();
    let case = target.path().join("tampered.vmbackup");
    let mut broken = bytes.clone();
    let last = broken.len() - 1;
    broken[last] ^= 1;
    fs::write(&case, broken).unwrap();
    assert!(restore(&target_store, &target_conn, &case, PASSWORD).is_err());
    fs::write(&case, &bytes[..last]).unwrap();
    assert!(restore(&target_store, &target_conn, &case, PASSWORD).is_err());
    assert!(restore(
        &target_store,
        &target_conn,
        &portable_path,
        "incorrect test password"
    )
    .is_err());
    assert!(restore(&target_store, &target_conn, &device_path, "").is_err());
    assert!(!target.path().join("config/active-set").exists());
    assert!(!target_store.restore_pending.load(Ordering::Acquire));
    assert_eq!(
        target_conn
            .query_row("SELECT archive_no FROM residents", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "P6-KEEP"
    );
    assert_eq!(
        target_conn
            .query_row("SELECT count(*) FROM backup_history", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(fs::read_dir(target.path().join("temp")).unwrap().count(), 0);

    let restored = restore(&target_store, &target_conn, &portable_path, PASSWORD).unwrap();
    assert!(target_store.restore_pending.load(Ordering::Acquire));
    assert_eq!(restored.attachments, 1);
    let old_backup: String = target_conn
        .query_row(
            "SELECT id FROM backup_history WHERE mode='before_restore' AND status='verified'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    drop(target_conn);
    drop(target_store);
    let target_store = LocalStorage::initialize(target.path()).unwrap();
    assert_ne!(target_store.data, target.path());
    assert_eq!(target_store.master.as_ref(), source_store.master.as_ref());
    assert_eq!(
        target_store
            .attachments
            .load(&attachment)
            .unwrap()
            .as_slice(),
        DATA
    );
    assert_ne!(
        fs::read(source.path().join("database/master.dpapi")).unwrap(),
        fs::read(target_store.data.join("database/master.dpapi")).unwrap()
    );
    let target_conn = target_store.connection.lock().unwrap();
    assert_eq!(
        configuration::settings(&target_conn).unwrap().office,
        "Synthetic village"
    );
    assert_eq!(
        target_conn
            .query_row("SELECT archive_no FROM residents", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "P6-F1"
    );
    assert_eq!(
        target_conn
            .query_row("SELECT count(*) FROM backup_history", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    let original = local_backup(&target_store, &target_conn, &old_backup).unwrap();
    restore(&target_store, &target_conn, &original, "").unwrap();
    drop(target_conn);
    drop(target_store);
    let recovered = LocalStorage::initialize(target.path()).unwrap();
    assert_eq!(
        recovered
            .connection
            .lock()
            .unwrap()
            .query_row("SELECT archive_no FROM residents", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "P6-KEEP"
    );
    assert_eq!(fs::read_dir(target.path().join("temp")).unwrap().count(), 0);
    assert_eq!(
        fs::read_dir(target.path().join("data-sets"))
            .unwrap()
            .count(),
        2
    );
}

#[test]
fn automatic_catches_up_once_per_day_and_preserves_a_verified_copy() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let mut config = configuration::Settings::default();
    config.backup_time = "00:00".into();
    config.retention = 1;
    configuration::write(&conn, config.clone()).unwrap();
    assert!(automatic_check(&store, &conn).unwrap());
    assert!(!automatic_check(&store, &conn).unwrap());
    assert_eq!(fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
    let manual = create(&store, &conn, "manual", None, true).unwrap();
    let path = local_backup(&store, &conn, &manual.id).unwrap();
    assert_eq!(fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
    assert_eq!(
        stage(dir.path(), &path, "", &conn)
            .unwrap()
            .details
            .attachments,
        0
    );
    assert_eq!(
        conn.query_row(
            "SELECT status FROM backup_history WHERE mode='automatic'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "removed"
    );
    assert!(
        conn.query_row(
            "SELECT count(*) FROM operation_logs WHERE module='backup' AND outcome='success'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap()
            >= 2
    );
    config.automatic = false;
    configuration::write(&conn, config).unwrap();
    conn.execute("DELETE FROM backup_history WHERE mode='automatic'", [])
        .unwrap();
    assert!(!automatic_check(&store, &conn).unwrap());
    let device = dir.path().join("config/backup.dpapi");
    fs::remove_file(&device).unwrap();
    assert!(create(&store, &conn, "manual", None, true).is_err());
    assert!(!device.exists());
    assert_eq!(fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
}

#[test]
fn missing_attachments_fail_snapshot_without_publishing_a_package() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let attachment = seed(&store, &conn);
    fs::remove_file(store.attachments.path(attachment.id)).unwrap();
    assert!(create(&store, &conn, "manual", None, true).is_err());
    assert_eq!(fs::read_dir(dir.path().join("backups")).unwrap().count(), 0);
    assert_eq!(
        conn.query_row("SELECT status FROM backup_history", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "failed"
    );
    assert_eq!(
        conn.query_row("SELECT archive_no FROM residents", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "P6-F1"
    );
}

#[test]
fn corrupt_registered_backup_does_not_displace_an_intact_version() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let oldest = create(&store, &conn, "manual", None, false).unwrap();
    let damaged = create(&store, &conn, "manual", None, false).unwrap();
    let path = local_backup(&store, &conn, &damaged.id).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&path, bytes).unwrap();
    let latest = create(&store, &conn, "manual", None, false).unwrap();
    prune(&store, &conn, 2, &latest.id).unwrap();
    assert!(open_registered(&store, &conn, &oldest.id).is_ok());
    assert!(open_registered(&store, &conn, &latest.id).is_ok());
    assert!(open_registered(&store, &conn, &damaged.id).is_err());
    assert!(path.exists());
    let result: String = conn
        .query_row(
            "SELECT result_code FROM backup_history WHERE id=?1 AND status='failed'",
            [&damaged.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(result, "invalid_backup");
}

#[test]
fn emergency_recovery_works_without_live_keys_and_preserves_original_files() {
    let root = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(root.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let attachment = seed(&store, &conn);
    let copy = create(&store, &conn, "manual", None, false).unwrap();
    let path = local_backup(&store, &conn, &copy.id).unwrap();
    drop(conn);
    drop(store);
    let key = root.path().join("database/master.dpapi");
    let held = root.path().join("database/master.dpapi.held");
    fs::rename(&key, &held).unwrap();
    let original_db = fs::read(db_file(root.path())).unwrap();
    let original_key = fs::read(&held).unwrap();
    let session = StorageSession::acquire(root.path()).unwrap();
    assert!(session.load().is_err());
    assert!(StorageSession::acquire(root.path()).is_err());
    let checked = emergency_recovery(&session, files::locked(&path).unwrap(), "", false).unwrap();
    assert_eq!(checked.attachments, 1);
    assert!(!root.path().join("config/active-set").exists());
    let restored = emergency_recovery(&session, files::locked(&path).unwrap(), "", true).unwrap();
    assert!(restored.emergency);
    assert!(*session.recovery_pending.lock().unwrap());
    assert_eq!(fs::read(db_file(root.path())).unwrap(), original_db);
    assert_eq!(fs::read(held).unwrap(), original_key);
    assert!(!key.exists());
    drop(session);
    let reopened = LocalStorage::initialize(root.path()).unwrap();
    assert_eq!(
        reopened.attachments.load(&attachment).unwrap().as_slice(),
        DATA
    );
    let conn = reopened.connection.lock().unwrap();
    let summary: String = conn
        .query_row(
            "SELECT summary_code FROM operation_logs WHERE action='restore' AND outcome='success'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(summary, "emergency_recovery");
}
