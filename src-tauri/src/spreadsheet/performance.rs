use super::*;
use std::time::{Duration, Instant};

fn peak_mem() -> usize {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        remaining: [usize; 7],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut Counters,
            size: u32,
        ) -> i32;
    }
    let cb = std::mem::size_of::<Counters>() as u32;
    let mut counters = Counters {
        cb,
        page_faults: 0,
        peak_working_set: 0,
        remaining: [0; 7],
    };
    assert_ne!(
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) },
        0
    );
    counters.peak_working_set
}

fn table_work(target: Target, bytes: &[u8]) -> Work {
    let labels = source::population_fields(target);
    let source = Source::new("性能合成.csv".into(), STANDARD.encode(bytes)).unwrap();
    let sheet = "CSV".to_owned();
    let table = source.worksheet(&sheet, &labels, None).unwrap();
    assert!(!table.needs_header_confirmation);
    let mapping = source::suggest(&table.headers, &labels);
    source::validate_mapping(target, &table.headers, &mapping).unwrap();
    Work {
        target,
        source,
        sheet,
        table,
        mapping,
        valid_only: false,
        retry_batch: None,
    }
}

fn db_bytes(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT page_count*page_size FROM pragma_page_count(),pragma_page_size()",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn run_cycle(
    store: &LocalStorage,
    conn: &mut Connection,
    target: Target,
    input: &[u8],
    expected: usize,
) {
    let db_start = db_bytes(conn);
    let parse_at = Instant::now();
    let work = table_work(target, input);
    let parse = parse_at.elapsed();
    let check_at = Instant::now();
    let p = preview(store, conn, &work, &Job::default()).unwrap();
    let check = check_at.elapsed();
    assert_eq!(p.counts.insert, expected);
    assert_eq!(p.counts.duplicate + p.counts.invalid, 0);
    let write_at = Instant::now();
    commit(store, conn, &work, &p.token.unwrap(), &Job::default()).unwrap();
    let elapsed = write_at.elapsed();
    println!(
        "P10_PERF {}",
        serde_json::json!({"module":target.table(),"rows":expected,"sourceBytes":input.len(),
            "parseMs":parse.as_millis(),"previewMs":check.as_millis(),
            "commitWithRecheckMs":elapsed.as_millis(),"peakWorkingSetBytes":peak_mem(),"databaseGrowthBytes":db_bytes(conn)-db_start})
    );
    let repeated = preview(store, conn, &work, &Job::default()).unwrap();
    assert_eq!(repeated.counts.unchanged, expected);
    assert!(repeated.token.is_none());
}

#[test]
#[ignore = "run separately for each VILLAGE_P10_PERF_ROWS size"]
fn p10_measurement() {
    use std::fmt::Write as _;
    let size: usize = std::env::var("VILLAGE_P10_PERF_ROWS")
        .unwrap()
        .parse()
        .unwrap();
    assert!([100, 1000, 5000, 9999].contains(&size));
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let mut input =
        String::from("隔离性能名册\n\n档案编号,姓名,出生日期,性别,身份证,电话,现住址\n");
    let weights = [7u32, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    for i in 0..size {
        let year = 1980 + i / 1000;
        let base = format!("990101{year}0101{:03}", i % 1000);
        let sum: u32 = base
            .bytes()
            .zip(weights)
            .map(|(digit, w)| u32::from(digit - b'0') * w)
            .sum();
        let card = b"10X98765432"[(sum % 11) as usize] as char;
        writeln!(
            input,
            "T{i:06},合成测量居民{i:06},{year}-01-01,{},{}{card},000001234567,合成地址",
            if i % 2 == 0 { "女" } else { "男" },
            base
        )
        .unwrap();
    }
    run_cycle(&store, &mut conn, Target::Residents, input.as_bytes(), size);
    if size == 9999 {
        let mut families = String::from("家庭编号,个人档案编号,与户主关系,家庭地址\n");
        for i in 0..4000 {
            writeln!(
                families,
                "HF{:04},T{i:06},{},合成地址",
                i / 2,
                if i % 2 == 0 { "户主" } else { "子女" }
            )
            .unwrap();
        }
        run_cycle(
            &store,
            &mut conn,
            Target::HouseholdMembers,
            families.as_bytes(),
            4000,
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM households", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2000
        );
    }
}

#[test]
fn p10_mass_duplicates_and_bad_rows_never_get_a_commit_token() {
    use std::fmt::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let mut input = String::from("编号,姓名,出生日期\n");
    for i in 0..5000 {
        writeln!(
            input,
            "0001,合成重复,2004-01-02\nERR-{i},合成错误{i},1900-02-29"
        )
        .unwrap();
    }
    let work = table_work(Target::Residents, input.as_bytes());
    let result = preview(&store, &mut conn, &work, &Job::default()).unwrap();
    assert_eq!(
        (
            result.counts.insert,
            result.counts.duplicate,
            result.counts.invalid
        ),
        (1, 4999, 5000)
    );
    assert!(result.token.is_none());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM residents", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
#[ignore = "used by force-stop test, never against live data"]
fn p10_import_child() {
    let root = std::path::PathBuf::from(std::env::var_os("VILLAGE_P10_CRASH_FIXTURE").unwrap());
    let store = LocalStorage::initialize(&root).unwrap();
    let work = table_work(
        Target::Residents,
        "姓名,档案编号\n测试001,CRASH-1\n测试002,CRASH-2".as_bytes(),
    );
    let mut conn = store.connection.lock().unwrap();
    let preview = preview(&store, &mut conn, &work, &Job::default()).unwrap();
    let job = Job::default().pause_during_write(root.join("p10-mid-write"));
    commit(&store, &mut conn, &work, &preview.token.unwrap(), &job).unwrap();
    panic!("expected the parent to terminate the process");
}

#[test]
fn p10_force_stop_import_after_first_row_leaves_no_rows_or_batch() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("p10-mid-write");
    let mut process = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "spreadsheet::performance::p10_import_child",
        ])
        .env("VILLAGE_P10_CRASH_FIXTURE", dir.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(30);
    while !marker.is_file() && Instant::now() < limit {
        if process.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let reached = marker.is_file();
    let _ = process.kill();
    let _ = process.wait();
    assert!(reached, "worker did not reach the in-transaction write");
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    for sql in [
        "SELECT count(*) FROM residents",
        "SELECT count(*) FROM import_batches",
        "SELECT count(*) FROM import_batch_changes",
    ] {
        assert_eq!(conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }
}
