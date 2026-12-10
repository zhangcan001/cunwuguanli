use crate::security::Secret;
use rusqlite::{ffi, Connection, OpenFlags, TransactionBehavior};
use std::{path::Path, time::Duration};
use zeroize::Zeroizing;

const MIGRATIONS: &[(&str, &str)] = &[
    ("core", include_str!("../migrations/001_core.sql")),
    ("business", include_str!("../migrations/002_business.sql")),
    (
        "collection_history",
        include_str!("../migrations/003_collection_history.sql"),
    ),
    (
        "resident_archive_numbers",
        include_str!("../migrations/004_resident_archive_numbers.sql"),
    ),
    (
        "import_batch_review",
        include_str!("../migrations/005_import_batch_review.sql"),
    ),
    (
        "collective_vouchers",
        include_str!("../migrations/006_collective_vouchers.sql"),
    ),
];
const MIGRATION_LEDGER: &str = include_str!("../migrations/000_ledger.sql");

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("数据库操作失败")]
    Sql(#[from] rusqlite::Error),
    #[error("SQLCipher 不可用或密钥无法应用")]
    CipherUnavailable,
    #[error("数据库版本记录不一致或来自较新的软件")]
    UnsupportedVersion,
    #[error("数据库来自更新版本。请使用新版软件，不要覆盖当前数据。")]
    NewerVersion,
    #[error("数据库升级前的保护性备份未通过验证。未升级原库，请检查磁盘空间、备份目录权限及附件完整性后重启。")]
    UpgradeBackup,
    #[error("数据库迁移未完成。原库事务已回滚；请保留升级保护备份。")]
    UpgradeFailed,
}

pub fn open(path: &Path, key: &Secret, create: bool) -> Result<(Connection, String), Error> {
    let (mut conn, version) = connect(path, key, create)?;
    if !create && schema_version(&conn)? != supported_version() {
        return Err(Error::UnsupportedVersion);
    }
    migrate(&mut conn, MIGRATIONS)?;
    Ok((conn, version))
}

/// The caller holds the application storage lock; no live schema writes are
/// allowed until the exact pre-upgrade snapshot has been checked and published.
pub(crate) fn open_protected(
    path: &Path,
    key: &Secret,
    protect: impl FnOnce(&Connection, i64) -> Result<(), Error>,
) -> Result<(Connection, String), Error> {
    let (mut conn, cipher) = connect(path, key, false)?;
    let current = schema_version(&conn)?;
    if current > supported_version() {
        return Err(Error::NewerVersion);
    }
    if current < 1 {
        return Err(Error::UnsupportedVersion);
    }
    if current < supported_version() {
        conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        protect(&conn, current)?;
        migrate_checked(&mut conn, MIGRATIONS, true).map_err(|_| Error::UpgradeFailed)?;
    } else {
        migrate(&mut conn, MIGRATIONS)?;
    }
    Ok((conn, cipher))
}

fn connect(path: &Path, key: &Secret, create: bool) -> Result<(Connection, String), Error> {
    if !create
        && !std::fs::metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() >= 512)
    {
        return Err(Error::Sql(rusqlite::Error::InvalidQuery));
    }
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let conn = Connection::open_with_flags(path, flags)?;
    // SQLCipher interprets the ASCII x'...' representation as a 32-byte raw key.
    let hex = b"0123456789abcdef";
    let mut literal = Zeroizing::new([b'\''; 67]);
    literal[0] = b'x';
    for (index, byte) in key.iter().copied().enumerate() {
        literal[2 + 2 * index] = hex[(byte >> 4) as usize];
        literal[3 + 2 * index] = hex[(byte & 15) as usize];
    }
    let result =
        unsafe { ffi::sqlite3_key(conn.handle(), literal.as_ptr().cast(), literal.len() as i32) };
    if result != ffi::SQLITE_OK {
        return Err(Error::CipherUnavailable);
    }
    let version = conn
        .query_row("PRAGMA cipher_version", [], |row| row.get::<_, String>(0))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or(Error::CipherUnavailable)?;
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
        row.get::<_, i64>(0)
    })?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY;")?;
    let enabled: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    if enabled != 1 {
        return Err(Error::Sql(rusqlite::Error::InvalidQuery));
    }
    Ok((conn, version))
}

pub fn schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

pub(crate) fn supported_version() -> i64 {
    MIGRATIONS.len() as i64
}

pub(crate) fn schema_reference() -> Result<Connection, Error> {
    schema_reference_at(supported_version())
}

fn schema_reference_at(version: i64) -> Result<Connection, Error> {
    if !(1..=supported_version()).contains(&version) {
        return Err(Error::UnsupportedVersion);
    }
    let mut conn = Connection::open_in_memory()?;
    migrate(&mut conn, &MIGRATIONS[..version as usize])?;
    Ok(conn)
}

pub(crate) fn schema_objects(conn: &Connection) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut statement = conn.prepare(
        "SELECT type,name,sql FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*'
        AND sql IS NOT NULL ORDER BY type,name",
    )?;
    let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    rows.collect()
}

pub(crate) fn open_snapshot(
    path: &Path,
    key: &Secret,
    declared: i64,
) -> Result<(Connection, String), Error> {
    let (mut conn, cipher) = connect(path, key, false)?;
    if schema_version(&conn)? != declared {
        return Err(Error::UnsupportedVersion);
    }
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    if schema_objects(&conn)? != schema_objects(&schema_reference_at(declared)?)? {
        return Err(Error::UnsupportedVersion);
    }
    verify_integrity(&conn)?;
    migrate_checked(&mut conn, MIGRATIONS, true)?;
    Ok((conn, cipher))
}

fn verify_integrity(conn: &Connection) -> Result<(), Error> {
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok"
        || conn
            .prepare("PRAGMA cipher_integrity_check")?
            .query([])?
            .next()?
            .is_some()
        || conn
            .prepare("PRAGMA foreign_key_check")?
            .query([])?
            .next()?
            .is_some()
    {
        return Err(Error::Sql(rusqlite::Error::InvalidQuery));
    }
    Ok(())
}

pub(crate) fn migrate(conn: &mut Connection, migrations: &[(&str, &str)]) -> Result<(), Error> {
    migrate_checked(conn, migrations, false)
}

fn migrate_checked(
    conn: &mut Connection,
    migrations: &[(&str, &str)],
    verify: bool,
) -> Result<(), Error> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = schema_version(&tx)?;
    if current < 0 || current as usize > migrations.len() {
        return Err(Error::UnsupportedVersion);
    }
    if current == 0 {
        let objects: i64 = tx.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*'",
            [],
            |row| row.get(0),
        )?;
        if objects != 0 {
            return Err(Error::UnsupportedVersion);
        }
        tx.execute_batch(MIGRATION_LEDGER)?;
    } else {
        let mut ledger =
            tx.prepare("SELECT version, name FROM schema_migrations ORDER BY version")?;
        let actual = ledger
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if actual.len() != current as usize
            || actual.iter().zip(migrations).enumerate().any(
                |(i, ((version, name), (expected, _)))| {
                    *version != i as i64 + 1 || name != expected
                },
            )
        {
            return Err(Error::UnsupportedVersion);
        }
    }
    for (index, (name, sql)) in migrations.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations(version,name,applied_at) VALUES (?1,?2,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            (version, *name),
        )?;
        tx.pragma_update(None, "user_version", version)?;
    }
    if verify {
        let integrity: String = tx.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if integrity != "ok"
            || tx
                .prepare("PRAGMA foreign_key_check")?
                .query([])?
                .next()?
                .is_some()
        {
            return Err(Error::Sql(rusqlite::Error::InvalidQuery));
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn fixture_at(path: &Path, key: &Secret, version: usize) -> Connection {
    let (mut conn, _) = connect(path, key, true).unwrap();
    migrate(&mut conn, &MIGRATIONS[..version]).unwrap();
    conn
}

#[cfg(test)]
pub(crate) fn fixture_connect(path: &Path, key: &Secret) -> (Connection, String) {
    connect(path, key, false).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::{derive, random_secret};
    use std::fs;

    #[test]
    fn encrypted_database_reopens_with_only_the_right_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("village.db");
        let key = derive(&random_secret().unwrap(), b"sqlcipher");
        let (conn, cipher) = open(&path, &key, true).unwrap();
        conn.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,?2,?3)",
            (
                "00000000-0000-4000-8000-000000000001",
                "P0-001",
                "P0-private-fixture",
            ),
        )
        .unwrap();
        drop(conn);
        let bytes = fs::read(&path).unwrap();
        assert_ne!(&bytes[..16], b"SQLite format 3\0");
        assert!(!bytes
            .windows(18)
            .any(|window| window == b"P0-private-fixture"));
        let wrong = random_secret().unwrap();
        assert!(matches!(open(&path, &wrong, false), Err(Error::Sql(error))
            if error.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase)));
        let no_key = Connection::open(&path).unwrap();
        assert!(no_key
            .query_row("SELECT count(*) FROM residents", [], |row| row
                .get::<_, i64>(0))
            .is_err());
        let (conn, _) = open(&path, &key, false).unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT name FROM residents WHERE archive_no=?1",
                ["P0-001"],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "P0-private-fixture"
        );
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
        let mut statement = conn.prepare("PRAGMA cipher_integrity_check").unwrap();
        assert!(statement.query([]).unwrap().next().unwrap().is_none());
        println!("SQLCipher {cipher}; encrypted header; wrong/no key rejected; correct key read/write; integrity OK");
    }

    #[test]
    #[ignore = "only run as the child of killed_migration_reopens_original_database"]
    fn p9_interrupted_writer_child() {
        let root = std::path::PathBuf::from(std::env::var_os("VILLAGE_P9_CRASH_TEST").unwrap());
        let key = crate::storage::open_key(&root.join("test.dpapi")).unwrap();
        let (mut conn, _) = connect(&root.join("v2.db"), &key, false).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; PRAGMA cache_size=3;",
        )
        .unwrap();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        tx.execute_batch(
            "CREATE TABLE staged_ddl(id PRIMARY KEY, payload BLOB);
            WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<64)
            INSERT INTO staged_ddl SELECT i,zeroblob(8192) FROM n;",
        )
        .unwrap();
        tx.pragma_update(None, "user_version", supported_version())
            .unwrap();
        tx.execute("DELETE FROM residents", []).unwrap();
        fs::write(root.join("ready"), b"uncommitted").unwrap();
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    #[test]
    fn killed_migration_reopens_original_database() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        let path = root.join("v2.db");
        let key = random_secret().unwrap();
        fs::write(
            root.join("test.dpapi"),
            crate::security::protect(&key).unwrap(),
        )
        .unwrap();
        let conn = fixture_at(&path, &key, 2);
        conn.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P9-KEEP','test only')",
            ["00000000-0000-4000-8000-000000000001"],
        )
        .unwrap();
        drop(conn);

        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "database::tests::p9_interrupted_writer_child",
            ])
            .env("VILLAGE_P9_CRASH_TEST", root)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let limit = std::time::Instant::now() + Duration::from_secs(15);
        while !root.join("ready").is_file() && std::time::Instant::now() < limit {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let ready = root.join("ready").is_file();
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            ready,
            "child must reach the uncommitted DDL before being killed"
        );
        let (conn, _) = connect(&path, &key, false).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 2);
        assert!(conn.prepare("SELECT * FROM staged_ddl").is_err());
        assert_eq!(
            conn.query_row("SELECT archive_no FROM residents", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "P9-KEEP"
        );
        verify_integrity(&conn).unwrap();
        conn.pragma_update(None, "user_version", 100).unwrap();
        drop(conn);
        assert!(matches!(
            open_protected(&path, &key, |_, _| panic!("must not prepare any upgrade")),
            Err(Error::NewerVersion)
        ));
    }

    #[test]
    fn lbc_upgrade_keeps_uuids_links_and_existing_valid_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        let key = random_secret().unwrap();
        let a = "00000000-0000-4000-8000-000000000001";
        let b = "00000000-0000-4000-8000-000000000002";
        let c = "00000000-0000-4000-8000-000000000003";
        let relation = "00000000-0000-4000-8000-000000000004";
        let old = fixture_at(&path, &key, 3);
        old.execute(
            "INSERT INTO residents (id,archive_no,name,deleted_at) VALUES
            (?1,'OLD-B','合成乙','2026-12-01T00:00:00.000Z'),
            (?2,'LBC-0002','合成甲',NULL),(?3,'OLD-A','合成丙',NULL)",
            [a, b, c],
        )
        .unwrap();
        old.execute(
            "INSERT INTO resident_events(id,resident_id,event_type,event_date,source)
            VALUES (?1,?2,'registration','2026-12-01','population')",
            [relation, c],
        )
        .unwrap();
        drop(old);
        let (new, _) = open_protected(&path, &key, |old, version| {
            assert_eq!(version, 3);
            assert_eq!(
                old.query_row("SELECT archive_no FROM residents WHERE id=?1", [c], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
                "OLD-A"
            );
            Ok(())
        })
        .unwrap();
        use crate::population::archive_numbers as codes;
        for (code, id) in [
            ("OLD-A", c),
            ("LBC-0001", c),
            ("LBC-0002", b),
            ("OLD-B", a),
            ("LBC-0003", a),
        ] {
            assert_eq!(codes::resolve(&new, code).unwrap().as_deref(), Some(id));
        }
        assert_eq!(codes::last_issued(&new).unwrap(), 3);
        assert_eq!(
            new.query_row(
                "SELECT resident_id FROM resident_events WHERE id=?1",
                [relation],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            c
        );
        verify_integrity(&new).unwrap();
    }

    #[test]
    fn lbc_upgrade_refuses_more_than_capacity_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        let key = random_secret().unwrap();
        let old = fixture_at(&path, &key, 3);
        old.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<10000)
            INSERT INTO residents(id,archive_no,name) SELECT printf('00000000-0000-4000-8000-%012d',i),
            printf('OLD-%04d',i),'测试档案' FROM n").unwrap();
        drop(old);
        assert!(matches!(
            open_protected(&path, &key, |_, _| Ok(())),
            Err(Error::UpgradeFailed)
        ));
        let (conn, _) = fixture_connect(&path, &key);
        assert_eq!(schema_version(&conn).unwrap(), 3);
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM residents WHERE archive_no GLOB 'OLD-*'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            10000
        );
        assert!(conn
            .prepare("SELECT * FROM resident_archive_aliases")
            .is_err());
    }

    #[test]
    fn migration_preserves_rows_and_rolls_back_ddl_and_version() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("v1.db");
        let key = random_secret().unwrap();
        let (mut conn, _) = connect(&path, &key, true).unwrap();
        migrate(&mut conn, &MIGRATIONS[..1]).unwrap();
        conn.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,?2,?3)",
            (
                "00000000-0000-4000-8000-000000000002",
                "P0-002",
                "迁移前档案",
            ),
        )
        .unwrap();
        drop(conn);
        let (mut conn, _) = connect(&path, &key, false).unwrap();
        let (name, first) = MIGRATIONS[0];
        let invalid = [
            (name, first),
            (
                "invalid",
                "CREATE TABLE lost(id); INSERT INTO missing VALUES(1);",
            ),
        ];
        assert!(migrate(&mut conn, &invalid).is_err());
        assert_eq!(schema_version(&conn).unwrap(), 1);
        assert!(conn.prepare("SELECT * FROM lost").is_err());
        migrate(&mut conn, MIGRATIONS).unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), supported_version());
        assert_eq!(
            conn.query_row("SELECT name FROM residents", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "迁移前档案"
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM schema_migrations", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            supported_version()
        );
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(
            migrate(&mut conn, MIGRATIONS),
            Err(Error::UnsupportedVersion)
        ));
        println!("migration preserved data; failed DDL rolled back; repeat safe; future version rejected");
    }

    #[test]
    fn archived_collection_balance_is_available_after_opening_v2_snapshot() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("v2.db");
        let key = random_secret().unwrap();
        let (mut conn, _) = connect(&path, &key, true).unwrap();
        migrate(&mut conn, &MIGRATIONS[..2]).unwrap();
        conn.execute_batch(
            "INSERT INTO households(id,household_no,household_name)
              VALUES('00000000-0000-4000-8000-000000000001','H01','合成家庭');
            INSERT INTO collection_projects(id,name,year,subject_type,standard_cents,status)
              VALUES('00000000-0000-4000-8000-000000000002','合成项目',2026,'household',10000,'active');
            INSERT INTO collection_records(id,project_id,subject_type,household_id,due_cents,paid_cents,payment_date,deleted_at)
              VALUES('00000000-0000-4000-8000-000000000003','00000000-0000-4000-8000-000000000002','household',
                    '00000000-0000-4000-8000-000000000001',10000,3000,'2026-03-01','2026-03-02T00:00:00.000Z');",
        ).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM collection_balances", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        drop(conn);
        let (conn, _) = open_snapshot(&path, &key, 2).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), supported_version());
        assert_eq!(
            schema_objects(&conn).unwrap(),
            schema_objects(&schema_reference().unwrap()).unwrap()
        );
        let record = conn
            .query_row(
                "SELECT b.unpaid_cents,b.payment_status,r.deleted_at FROM collection_balances b
             JOIN collection_records r ON b.id=r.id",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            record,
            (7000, "partial".into(), "2026-03-02T00:00:00.000Z".into())
        );
    }
}
