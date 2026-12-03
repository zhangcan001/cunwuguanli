use super::*;
use std::time::Instant;

#[test]
fn p7_large_database_backup_preserves_cross_module_links_and_totals() {
    backup_scale(32, 256 * 1024, false);
}

#[test]
#[ignore = "P12 capacity test; run explicitly against synthetic temporary databases"]
fn p12_attachment_pressure() {
    // Eight files at the existing per-file ceiling, not a new supported ceiling.
    backup_scale(8, 32 * 1024 * 1024, true);
}

fn backup_scale(attachment_count: i64, attachment_bytes: usize, pressure: bool) {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(source.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    let db_rows = 10_000_i64;
    let mut bytes = vec![0x4a_u8; attachment_bytes];
    let begin = Instant::now();
    let tx = conn.unchecked_transaction().unwrap();
    tx.execute_batch(
        "WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<10000)
         INSERT INTO residents(id,archive_no,name,birth_date)
         SELECT printf('10000000-0000-4000-8000-%012x',i),
                printf('P7-R%05d',i),printf('P7 Synthetic %05d',i),'1980-01-01' FROM seq;
         WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<5000)
         INSERT INTO households(id,household_no,household_name)
         SELECT printf('20000000-0000-4000-8000-%012x',i),
                printf('P7-H%05d',i),printf('P7 Household %05d',i) FROM seq;
         WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<10000)
         INSERT INTO household_members(id,household_id,resident_id,relationship,is_head,start_date)
         SELECT printf('30000000-0000-4000-8000-%012x',i),
                printf('20000000-0000-4000-8000-%012x',(i+1)/2),
                printf('10000000-0000-4000-8000-%012x',i),
                CASE WHEN i%2=1 THEN 'head' ELSE 'child' END,i%2,'2026-01-01' FROM seq;
         WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<1000)
         INSERT INTO visit_records(id,household_id,visit_date,visitor_resident_id,content)
         SELECT printf('40000000-0000-4000-8000-%012x',i),
                printf('20000000-0000-4000-8000-%012x',i),'2026-06-01',
                printf('10000000-0000-4000-8000-%012x',2*i-1),'P7 Synthetic visit' FROM seq;
         WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<1000)
         INSERT INTO collective_fund_records(id,record_date,direction,category,amount_cents,summary,handled_by_resident_id)
         SELECT printf('50000000-0000-4000-8000-%012x',i),'2026-06-01',
                CASE WHEN i%2=1 THEN 'income' ELSE 'expense' END,'p7_fixture',
                i,'P7 Synthetic fund',printf('10000000-0000-4000-8000-%012x',2*i-1) FROM seq;",
    )
    .unwrap();
    let mut metadata = Vec::new();
    for i in 1..=attachment_count {
        bytes[0] = i as u8;
        let info = store.attachments.save(&bytes).unwrap();
        let key = info.id.to_string();
        let owner = format!("10000000-0000-4000-8000-{:012x}", 2 * i - 1);
        tx.execute(
            "INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,
               byte_size,encrypted_byte_size,sha256,encrypted_sha256)
             VALUES(?1,'residents',?2,'p7-synthetic.bin',?3,?4,?5,?6,?7)",
            params![
                key,
                owner,
                format!("{key}.vma"),
                info.byte_size as i64,
                info.encrypted_byte_size as i64,
                info.sha256,
                info.encrypted_sha256
            ],
        )
        .unwrap();
        metadata.push(info);
    }
    tx.commit().unwrap();
    let seed_ms = begin.elapsed().as_millis();
    let examine = |db: &Connection| {
        let begin = Instant::now();
        for (table, count) in [
            ("residents", db_rows),
            ("households", 5000),
            ("household_members", db_rows),
            ("visit_records", 1000),
            ("collective_fund_records", 1000),
            ("attachments", attachment_count),
        ] {
            assert_eq!(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                count
            );
        }
        let joined = db
            .query_row(
                "SELECT count(*),sum(CASE WHEN f.direction='income' THEN f.amount_cents ELSE -f.amount_cents END)
                 FROM visit_records v JOIN households h ON h.id=v.household_id
                 JOIN household_members m ON m.household_id=h.id AND m.is_current=1 AND m.is_head=1
                 JOIN residents r ON r.id=m.resident_id AND r.id=v.visitor_resident_id
                 JOIN collective_fund_records f ON f.handled_by_resident_id=r.id",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap();
        assert_eq!(joined, (1000, -500));
        assert_eq!(
            db.query_row(
                "SELECT r.archive_no FROM household_members m JOIN residents r ON r.id=m.resident_id
                 JOIN households h ON h.id=m.household_id WHERE h.household_no=?1 AND m.is_head=1",
                ["P7-H05000"],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "P7-R09999"
        );
        let query_ms = begin.elapsed().as_millis();
        assert_eq!(
            db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
            0
        );
        query_ms
    };

    let source_ms = examine(&conn);
    let begun = Instant::now();
    let backup = create(
        &store,
        &conn,
        "manual",
        Some("p7 synthetic backup password"),
        false,
    )
    .unwrap();
    let backup_ms = begun.elapsed().as_millis();
    let path = local_backup(&store, &conn, &backup.id).unwrap();
    assert_eq!(backup.verified.attachments as i64, attachment_count);
    let archive_size = fs::metadata(&path).unwrap().len();

    let destination = LocalStorage::initialize(target.path()).unwrap();
    let before = destination.connection.lock().unwrap();
    let begun = Instant::now();
    restore(&destination, &before, &path, "p7 synthetic backup password").unwrap();
    assert!(destination.restore_pending.load(Ordering::Acquire));
    drop(before);
    drop(destination);
    let reopened = LocalStorage::initialize(target.path()).unwrap();
    let restore_ms = begun.elapsed().as_millis();
    let dest = reopened.connection.lock().unwrap();
    let restored_ms = examine(&dest);
    let verify_at = Instant::now();
    for (index, info) in metadata.into_iter().enumerate() {
        bytes[0] = (index + 1) as u8;
        assert_eq!(reopened.attachments.load(&info).unwrap().as_slice(), bytes);
    }
    let verify_ms = verify_at.elapsed().as_millis();
    if pressure {
        println!("P12_PRESSURE attachment_each_bytes={attachment_bytes} total_plain_bytes={} attachment_read_verify_ms={verify_ms}", attachment_count as usize * attachment_bytes);
    }
    assert_eq!(fs::read_dir(target.path().join("temp")).unwrap().count(), 0);
    println!(
        "P7_SCALE residents={db_rows} households=5000 links={db_rows} visits=1000 funds=1000 \
         attachments={attachment_count} archive_bytes={archive_size} seed_ms={seed_ms} \
         source_query_ms={source_ms} backup_ms={backup_ms} restore_reopen_ms={restore_ms} \
         restored_query_ms={restored_ms}"
    );
}
