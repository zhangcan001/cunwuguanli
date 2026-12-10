use super::*;

const RESIDENT: &str = "00000000-0000-4000-8000-000000000001";
const DATA: &[u8] = b"P6 synthetic-only confidential archive";
const PASSWORD: &str = "portable P6 synthetic key";

fn upgrade_fixture(root: &Path, version: usize) -> security::Secret {
    for name in ["database", "attachments"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    let master = security::random_secret().unwrap();
    fs::write(
        root.join("database/master.dpapi"),
        security::protect(&master).unwrap(),
    )
    .unwrap();
    let conn = database::fixture_at(
        &db_file(root),
        &security::derive(&master, b"sqlcipher"),
        version,
    );
    conn.execute(
        "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P9-F1','P9 synthetic upgrade')",
        [RESIDENT],
    )
    .unwrap();
    master
}

#[test]
fn older_live_versions_require_a_verified_recoverable_backup_once() {
    for version in [1, 2, 3] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let master = upgrade_fixture(root, version);
        let source_key = security::derive(&master, b"sqlcipher");
        let (source, _) = database::fixture_connect(&db_file(root), &source_key);
        let attachments = AttachmentStore::new(
            root.join("attachments"),
            security::derive(&master, b"attachments"),
        );
        let info = (version >= 2).then(|| {
            let item = attachments.save(DATA).unwrap();
            let id = item.id.to_string();
            source.execute("INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,byte_size,encrypted_byte_size,sha256,encrypted_sha256)
                VALUES(?1,'residents',?2,'synthetic.txt',?3,?4,?5,?6,?7)",
                params![id,RESIDENT,format!("{id}.vma"),item.byte_size as i64,item.encrypted_byte_size as i64,item.sha256,item.encrypted_sha256]).unwrap();
            item
        });
        drop(source);
        // A path collision deterministically simulates an inaccessible backup destination.
        let protected = root.join("backups/pre-upgrade");
        fs::create_dir_all(root.join("backups")).unwrap();
        fs::write(&protected, b"not a directory").unwrap();
        let old_hash = package_hash(&db_file(root)).unwrap();
        assert!(matches!(
            LocalStorage::initialize(root),
            Err(crate::storage::Error::Database(
                database::Error::UpgradeBackup
            ))
        ));
        assert_eq!(package_hash(&db_file(root)).unwrap(), old_hash);
        fs::remove_file(&protected).unwrap();

        if let Some(item) = &info {
            let attachment = attachments.path(item.id);
            let original = fs::read(&attachment).unwrap();
            let mut corrupted = original.clone();
            corrupted[40] ^= 1;
            fs::write(&attachment, corrupted).unwrap();
            assert!(matches!(
                LocalStorage::initialize(root),
                Err(crate::storage::Error::Database(
                    database::Error::UpgradeBackup
                ))
            ));
            assert_eq!(package_hash(&db_file(root)).unwrap(), old_hash);
            assert_eq!(fs::read_dir(&protected).unwrap().count(), 0);
            fs::write(attachment, original).unwrap();
        }

        let live = LocalStorage::initialize(root).unwrap();
        assert_eq!(
            database::schema_version(&live.connection.lock().unwrap()).unwrap(),
            database::supported_version()
        );
        let backup = fs::read_dir(&protected)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let validated = stage(root, &backup, "", &database::schema_reference().unwrap()).unwrap();
        assert_eq!(validated.details.schema, version as i64);
        assert_eq!(validated.details.attachments, u64::from(version >= 2));
        assert_eq!(
            validated
                .connection
                .query_row(
                    "SELECT archive_no FROM residents WHERE id=?1",
                    [RESIDENT],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "LBC-0001"
        );
        assert_eq!(
            crate::population::archive_numbers::resolve(&validated.connection, "P9-F1")
                .unwrap()
                .as_deref(),
            Some(RESIDENT)
        );
        drop(validated);
        drop(live);
        let live = LocalStorage::initialize(root).unwrap();
        assert_eq!(fs::read_dir(&protected).unwrap().count(), 1);
        let conn = live.connection.lock().unwrap();
        restore(&live, &conn, &backup, "").unwrap();
        drop(conn);
        drop(live);
        let restored = LocalStorage::initialize(root).unwrap();
        assert_eq!(
            restored
                .connection
                .lock()
                .unwrap()
                .query_row("SELECT archive_no FROM residents", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "LBC-0001"
        );
        if let Some(info) = info {
            assert_eq!(restored.attachments.load(&info).unwrap().as_slice(), DATA);
        }
        let device = root.join("config/backup.dpapi");
        fs::remove_file(&device).unwrap();
        // Pre-upgrade snapshots themselves are enough to prohibit generating a different key.
        for entry in fs::read_dir(root.join("backups")).unwrap().flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|ext| ext == "vmbackup")
            {
                fs::remove_file(entry.path()).unwrap();
            }
        }
        assert!(format::device_key(root, true).is_err());
        assert!(!device.exists());
    }
}

#[test]
fn failed_and_interrupted_automatic_backup_retries_then_stops_after_success() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let item = seed(&store, &conn);
    let mut config = configuration::settings(&conn).unwrap();
    config.backup_time = "00:00".into();
    configuration::write(&conn, config).unwrap();
    let path = store.attachments.path(item.id);
    let good = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert!(automatic_check(&store, &conn).is_err());
    assert!(automatic_warning(&conn).unwrap());
    assert!(!automatic_check(&store, &conn).unwrap());
    let last: String = conn
        .query_row("SELECT finished_at FROM backup_history", [], |r| r.get(0))
        .unwrap();
    let offset = |seconds: &str| {
        conn.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ',?1,?2)",
            [&last, seconds],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    };
    assert!(!automatic_due(&conn, "00:00", &offset("+899 seconds")).unwrap());
    assert!(automatic_due(&conn, "00:00", &offset("+900 seconds")).unwrap());
    conn.execute("DELETE FROM backup_history", []).unwrap();
    conn.execute("INSERT INTO backup_history(id,file_name,mode,protection,schema_version,format_version,started_at)
        VALUES(?1,'interrupted.vmbackup','automatic','device',3,1,strftime('%Y-%m-%dT%H:%M:%fZ','now','-16 minutes'))",
        [id()]).unwrap();
    reconcile_interrupted(&conn).unwrap();
    assert!(automatic_warning(&conn).unwrap());
    assert_eq!(
        conn.query_row("SELECT result_code FROM backup_history", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "backup_interrupted"
    );
    fs::write(path, good).unwrap();
    assert!(automatic_check(&store, &conn).unwrap());
    assert!(!automatic_warning(&conn).unwrap());
    assert!(!automatic_check(&store, &conn).unwrap());
}

#[test]
fn restore_cannot_switch_when_marker_publication_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = LocalStorage::initialize(root).unwrap();
    let conn = store.connection.lock().unwrap();
    seed(&store, &conn);
    let backup = create(&store, &conn, "manual", None, false).unwrap();
    let path = local_backup(&store, &conn, &backup.id).unwrap();
    conn.execute("UPDATE residents SET archive_no='P9-LIVE'", [])
        .unwrap();
    let marker = root.join("config/active-set");
    // Prevent final rename once the new dataset has been fully staged.
    fs::create_dir(&marker).unwrap();
    assert!(restore(&store, &conn, &path, "").is_err());
    assert!(marker.is_dir());
    assert!(!store.restore_pending.load(Ordering::Acquire));
    assert_eq!(fs::read_dir(root.join("data-sets")).unwrap().count(), 1);
    fs::remove_dir(&marker).unwrap();
    drop(conn);
    drop(store);
    let reopened = LocalStorage::initialize(root).unwrap();
    assert_eq!(reopened.data, root);
    assert_eq!(
        reopened
            .connection
            .lock()
            .unwrap()
            .query_row("SELECT archive_no FROM residents", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "P9-LIVE"
    );
}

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
fn live_retention_prunes_only_verified_unchanged_entries() {
    let root = tempfile::tempdir().unwrap();
    let state: DatabaseState = Ok(LocalStorage::initialize(root.path()).unwrap());
    let store = state.as_ref().unwrap();
    let _job = store.backup_job.lock().unwrap();
    let old = create_live(&state, store, "manual", None).unwrap();
    let latest = create_live(&state, store, "manual", None).unwrap();
    let entries = access(&state, |_, conn| retention_entries(conn, &latest.id)).unwrap();
    let plan = plan_retention(store, 1, entries).unwrap();
    assert_eq!(plan.expired.len(), 1);
    assert_eq!(plan.expired[0].0.key, old.id);

    // A concurrent history change must not authorize deleting a stale candidate.
    access(&state, |_, conn| {
        let path = local_backup(store, conn, &old.id)?;
        conn.execute(
            "UPDATE backup_history SET byte_size=byte_size+1 WHERE id=?1",
            [&old.id],
        )
        .map_err(db)?;
        apply_retention(conn, plan)?;
        assert!(path.exists());
        conn.execute(
            "UPDATE backup_history SET byte_size=byte_size-1 WHERE id=?1",
            [&old.id],
        )
        .map_err(db)?;
        let mut settings = configuration::settings(conn)?;
        settings.retention = 1;
        configuration::write(conn, settings)?;
        Ok(())
    })
    .unwrap();
    prune_live(&state, store, &latest.id).unwrap();
    access(&state, |_, conn| {
        assert!(open_registered(store, conn, &latest.id).is_ok());
        let status: String = conn
            .query_row(
                "SELECT status FROM backup_history WHERE id=?1",
                [&old.id],
                |r| r.get(0),
            )
            .map_err(db)?;
        assert_eq!(status, "removed");
        assert_eq!(
            fs::read_dir(root.path().join("backups")).unwrap().count(),
            1
        );
        Ok(())
    })
    .unwrap();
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

#[test]
fn p13_sealed_backup_allows_reads_and_does_not_adopt_later_writes() {
    let dir = tempfile::tempdir().unwrap();
    let state: DatabaseState = Ok(LocalStorage::initialize(dir.path()).unwrap());
    let store = state.as_ref().unwrap();
    let _job = store.backup_job.lock().unwrap();
    let (key, filename, schema, protection, captured) = access(&state, |store, conn| {
        seed(store, conn);
        let (key, filename, schema, kind) = begin_backup(conn, "manual", None)?;
        Ok((key, filename, schema, kind, capture_backup(store, conn)?))
    })
    .unwrap();
    assert!(store.backup_job.try_lock().is_err());
    assert!(store.connection.try_lock().is_ok());

    access(&state, |_, conn| {
        assert_eq!(count_files(conn)?, 1);
        conn.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,'PERF-NEW','synthetic post-snapshot')",
            [id()],
        )
        .map_err(db)?;
        Ok(())
    })
    .unwrap();

    let staging = seal_captured(&store.root, captured, None, protection).unwrap();
    let packed = PackedBackup {
        key,
        filename,
        schema,
        staging,
    };
    let verified = verify_packed_backup(&store.root, &packed, None).unwrap();
    let reference = database::schema_reference().unwrap();
    {
        let snapshot = stage(&store.root, packed.staging.path(), "", &reference).unwrap();
        assert_eq!(snapshot.details.attachments, 1);
        assert_eq!(
            snapshot
                .connection
                .query_row("SELECT count(*) FROM residents", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    access(&state, |store, conn| {
        let result = finish_backup(store, conn, "manual", packed, verified)?;
        assert_eq!(result.verified.attachments, 1);
        assert_eq!(
            conn.query_row("SELECT count(*) FROM residents", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert!(open_registered(store, conn, &result.id).is_ok());
        Ok(())
    })
    .unwrap();
}
