use super::*;
use calamine::{Data, Reader, Xlsx};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use std::io::Cursor;

#[test]
fn p10_detects_title_blank_rows_vertical_merges_and_totals_with_excel_line_numbers() {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let format = Format::new();
    sheet
        .merge_range(0, 0, 0, 2, "隔离名册", &format)
        .unwrap()
        .write_string(1, 0, "制表日期：2026-02-01")
        .unwrap()
        .merge_range(3, 0, 4, 0, "姓名", &format)
        .unwrap()
        .merge_range(3, 1, 3, 2, "档案信息", &format)
        .unwrap()
        .write_string(4, 1, "编号")
        .unwrap()
        .write_string(4, 2, "现住址")
        .unwrap()
        .write_row(6, 0, ["合成名册", "00003", "隔离地址"])
        .unwrap()
        .write_string(8, 0, "合计")
        .unwrap()
        .write_number(8, 1, 1)
        .unwrap()
        .write_string(9, 0, "说明：合成文件")
        .unwrap();
    let bytes = book.save_to_buffer().unwrap();
    let source = Source::new("隔离.xlsx".into(), STANDARD.encode(bytes)).unwrap();
    let fields = source::population_fields(Target::Residents);
    let parsed = source.worksheet("Sheet1", &fields, None).unwrap();
    assert_eq!((parsed.header.start, parsed.header.end), (4, 5));
    assert!(!parsed.needs_header_confirmation);
    assert_eq!(parsed.skipped_rows, 2);
    assert_eq!(
        parsed.rows.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
        [7]
    );
    let map = source::suggest(&parsed.headers, &fields);
    assert_eq!(map["name"], 0);
    assert_eq!(map["archive_no"], 1);
    assert_eq!(map["current_address"], 2);
}

#[test]
fn p10_ambiguous_header_requires_explicit_range_in_population_api() {
    let raw = "历史名册\r\n\r\n甲列,乙列\r\n\n合成姓名,0003";
    let request = |header_range| Request {
        target: Target::Residents,
        name: "隔离.csv".into(),
        data: STANDARD.encode(raw),
        sheet: "CSV".into(),
        mapping: BTreeMap::from([("name".into(), 0), ("archive_no".into(), 1)]),
        header_range,
    };
    assert!(Work::parse(request(None))
        .err()
        .unwrap()
        .contains("表头位置不确定"));
    let work = Work::parse(request(Some(source::HeaderRange { start: 3, end: 3 }))).unwrap();
    assert_eq!(work.table.rows[0].0, 5);

    let ambiguous = Source::new(
        "隔离.csv".into(),
        STANDARD.encode("姓名,姓名,编号\n甲,甲,01"),
    )
    .unwrap();
    let fields = source::population_fields(Target::Residents);
    let candidate = ambiguous.worksheet("CSV", &fields, None).unwrap();
    assert!(!source::suggest(&candidate.headers, &fields).contains_key("name"));
}

#[test]
fn p10_checks_identity_date_and_gender_without_mutating_historical_data() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let data = csv(Target::Residents,
        "编号,姓名,身份证,性别,出生日期\nT1,合成甲,990101198001013215,男,1980年1月1日\nT2,合成乙,990101198001013207,男,1980-01-01\nT3,合成丙,99010119800101321X,男,1980-01-01\nT4,合成丁,990101198001013223,女,1980-01-02");
    let draft = preview(&store, &mut conn, &data, &Job::default()).unwrap();
    assert_eq!((draft.counts.insert, draft.counts.invalid), (1, 3));
    assert!(draft.rows[1].detail.contains("性别"));
    assert!(draft.rows[2].detail.contains("校验码"));
    assert!(draft.rows[3].detail.contains("日期"));
    assert!(validation::date("1900-02-29").is_err());
    assert_eq!(validation::date("2000.2.29").unwrap(), "2000-02-29");
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 0);
}

#[test]
fn p10_family_group_requires_strong_identity_supports_safe_undo_and_blocks_later_changes() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let roster=csv(Target::Residents,"编号,姓名,身份证\nPERSON-A,合成户主,990101198001013215\nPERSON-B,合成成员,\nPERSON-C,合成后来成员,");
    let draft = preview(&store, &mut conn, &roster, &Job::default()).unwrap();
    commit(
        &store,
        &mut conn,
        &roster,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let no_key = csv(
        Target::HouseholdMembers,
        "家庭编号,村民姓名,个人档案编号,与户主关系\n0008,合成户主,,户主",
    );
    assert!(preview(&store, &mut conn, &no_key, &Job::default())
        .unwrap()
        .token
        .is_none());
    let conflict = csv(
        Target::HouseholdMembers,
        "家庭编号,个人档案编号,与户主关系\n0008,PERSON-A,户主\n0009,PERSON-A,户主",
    );
    assert_eq!(
        preview(&store, &mut conn, &conflict, &Job::default())
            .unwrap()
            .counts
            .invalid,
        2
    );
    let source=csv(Target::HouseholdMembers,"家庭编号,个人档案编号,身份证,与户主关系,家庭地址\n0008,,990101198001013215,户主,合成地址\n0008,PERSON-B,,子女,合成地址");
    let draft = preview(&store, &mut conn, &source, &Job::default()).unwrap();
    assert_eq!(draft.counts.insert, 2);
    let batch = commit(
        &store,
        &mut conn,
        &source,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(integer(&conn, "SELECT count(*) FROM household_members"), 2);
    assert_eq!(text(&conn, "SELECT household_no FROM households"), "0008");
    let draft = preview(&store, &mut conn, &source, &Job::default()).unwrap();
    assert_eq!(draft.counts.unchanged, 2);
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert_eq!(integer(&conn, "SELECT count(*) FROM households"), 0);
    assert_eq!(integer(&conn, "SELECT count(*) FROM household_members"), 0);
    assert_eq!(integer(&conn, "SELECT count(*) FROM household_events"), 0);
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 3);

    let draft = preview(&store, &mut conn, &source, &Job::default()).unwrap();
    let batch = commit(
        &store,
        &mut conn,
        &source,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let next = csv(
        Target::HouseholdMembers,
        "家庭编号,个人档案编号,与户主关系\n0008,PERSON-C,其他",
    );
    let draft = preview(&store, &mut conn, &next, &Job::default()).unwrap();
    let later = commit(
        &store,
        &mut conn,
        &next,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert!(snapshots::undo(&mut conn, &store.import_snapshots, &batch).is_err());
    assert_eq!(integer(&conn, "SELECT count(*) FROM household_members"), 3);
    snapshots::undo(&mut conn, &store.import_snapshots, &later).unwrap();
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert_eq!(integer(&conn, "SELECT count(*) FROM household_members"), 0);
}

#[test]
fn p10_partial_import_keeps_invalid_rows_and_report_masks_by_default() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let mut work = csv(
        Target::Residents,
        "姓名,身份证\n合成合格,\n合成异常,99010119800101321X",
    );
    let full = preview(&store, &mut conn, &work, &Job::default()).unwrap();
    assert!(full.token.is_none());
    for originals in [false, true] {
        let workbook = issues::workbook(
            &work.table.rows,
            &work.table.headers,
            &["身份证"],
            full.rows
                .iter()
                .filter(|r| r.outcome == Outcome::Invalid)
                .map(|r| (r.row, r.detail.as_str())),
            originals,
        )
        .unwrap();
        let mut book = Xlsx::new(Cursor::new(STANDARD.decode(workbook).unwrap())).unwrap();
        let rows = book.worksheet_range("导入异常清单").unwrap();
        assert_eq!(rows[(1, 0)], Data::String("3".into()));
        assert_eq!(
            rows[(1, 5)],
            Data::String(
                if originals {
                    "99010119800101321X"
                } else {
                    "[已脱敏]"
                }
                .into()
            )
        );
        assert!(book.worksheet_formula("导入异常清单").unwrap().is_empty());
    }
    work.valid_only = true;
    let selected = preview(&store, &mut conn, &work, &Job::default()).unwrap();
    let token = selected.token.unwrap();
    work.valid_only = false;
    assert!(commit(&store, &mut conn, &work, &token, &Job::default()).is_err());
    work.valid_only = true;
    let batch = commit(&store, &mut conn, &work, &token, &Job::default()).unwrap();
    assert_eq!(integer(&conn, "SELECT invalid_rows FROM import_batches"), 1);
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 1);
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 0);
}

pub(super) fn fixture() -> (tempfile::TempDir, LocalStorage) {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    (dir, store)
}

fn work(target: Target, name: &str, data: &[u8], sheet: &str) -> Work {
    let data = STANDARD.encode(data);
    let source = Source::new(name.into(), data.clone()).unwrap();
    let fields = source::population_fields(target);
    let mapping = source::suggest(
        &source.worksheet(sheet, &fields, None).unwrap().headers,
        &fields,
    );
    Work::parse(Request {
        target,
        name: name.into(),
        data,
        sheet: sheet.into(),
        mapping,
        header_range: None,
    })
    .unwrap()
}

pub(super) fn csv(target: Target, data: &str) -> Work {
    work(target, "合成.csv", data.as_bytes(), "CSV")
}

fn integer(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn text(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn import_updates_and_inserts_then_undo_restores_fields_and_encrypted_values() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let first = csv(Target::Residents,"\u{feff}编号,姓名,现住址,身份证,电话,备注\n0001,合成赵,原地址,990101198001013215,18800001234,保留项目");
    let draft = preview(&store, &mut conn, &first, &Job::default()).unwrap();
    assert_eq!(draft.counts.insert, 1);
    let first_batch = commit(
        &store,
        &mut conn,
        &first,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let after_original = Records::new(&conn, Target::Residents.table()).unwrap();
    let resident_id = text(&conn, "SELECT id FROM residents");
    let original = after_original.get(&conn, &resident_id).unwrap();
    assert_eq!(original.text("source_import_batch_id"), first_batch);
    assert!(!original.text("id_number_enc").contains("99010119800101321"));
    let second = csv(Target::Residents,"档案编号,姓名,现住址,身份证,联系电话\n0001,合成赵,新地址,990101198001013215,18800005678\n0002,合成钱,独立地址,,");
    let draft = preview(&store, &mut conn, &second, &Job::default()).unwrap();
    assert_eq!((draft.counts.insert, draft.counts.update), (1, 1));
    assert!(draft.rows[0].detail.starts_with("现住址、联系电话"));
    assert!(draft.rows[0].detail.contains("警告"));
    let serialized = serde_json::to_string(&draft).unwrap();
    assert!(!serialized.contains("99010119800101321"));
    assert!(!serialized.contains("18800005678"));
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 1);
    assert_eq!(integer(&conn, "SELECT count(*) FROM resident_events"), 1);
    let second_batch = commit(
        &store,
        &mut conn,
        &second,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let updated = after_original.get(&conn, &resident_id).unwrap();
    assert_eq!(updated.text("current_address"), "新地址");
    assert_eq!(updated.text("remarks"), "保留项目");
    assert_ne!(updated.text("phone_hmac"), original.text("phone_hmac"));
    let again = preview(&store, &mut conn, &second, &Job::default()).unwrap();
    assert_eq!(again.counts.unchanged, 2);
    assert!(again.token.is_none());
    let ciphertext: Vec<u8> = conn.query_row("SELECT after_snapshot_enc FROM import_batch_changes WHERE before_snapshot_enc IS NOT NULL",[],|r|r.get(0)).unwrap();
    assert!(!ciphertext
        .windows("新地址".len())
        .any(|x| x == "新地址".as_bytes()));
    snapshots::undo(&mut conn, &store.import_snapshots, &second_batch).unwrap();
    let restored = after_original.get(&conn, &resident_id).unwrap();
    assert!(original.unchanged(&restored));
    assert_eq!(restored.text("phone_enc"), original.text("phone_enc"));
    assert_eq!(
        restored.text("id_number_enc"),
        original.text("id_number_enc")
    );
    assert_eq!(restored.text("source_import_batch_id"), first_batch);
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 1);
    assert_eq!(
        integer(
            &conn,
            "SELECT count(*) FROM resident_events WHERE source='import_undo'"
        ),
        1
    );
    assert_eq!(
        integer(
            &conn,
            "SELECT count(*) FROM import_batches WHERE status='reverted'"
        ),
        1
    );
    assert!(snapshots::undo(&mut conn, &store.import_snapshots, &second_batch).is_err());
    let draft = preview(&store, &mut conn, &second, &Job::default()).unwrap();
    assert!(
        draft.token.is_some(),
        "confirmed undo permits corrected reimport"
    );
}

#[test]
fn stale_preview_and_actual_mid_batch_error_cannot_create_partial_rows() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let seed = csv(
        Target::Households,
        "编号,家庭名称,住址\nH0,已有测试户,原地址",
    );
    let draft = preview(&store, &mut conn, &seed, &Job::default()).unwrap();
    commit(
        &store,
        &mut conn,
        &seed,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let input = csv(
        Target::Households,
        "编号,家庭名称,住址\nH0,已有测试户,导入新址\nH1,新增测试户,另一地址",
    );
    let old = preview(&store, &mut conn, &input, &Job::default()).unwrap();
    conn.execute(
        "UPDATE households SET address='手工修改' WHERE household_no='H0'",
        [],
    )
    .unwrap();
    assert!(commit(
        &store,
        &mut conn,
        &input,
        &old.token.unwrap(),
        &Job::default()
    )
    .unwrap_err()
    .contains("预览已失效"));
    assert_eq!(integer(&conn, "SELECT count(*) FROM households"), 1);
    assert_eq!(text(&conn, "SELECT address FROM households"), "手工修改");
    let draft = preview(&store, &mut conn, &input, &Job::default()).unwrap();
    // Reject the second row on the production write path, after the first row and snapshot are written.
    conn.execute_batch(
        "CREATE TEMP TRIGGER fixture_fail AFTER UPDATE OF source_import_batch_id ON households
        WHEN NEW.household_no='H1' BEGIN SELECT RAISE(ABORT,'fixture'); END;",
    )
    .unwrap();
    assert!(commit(
        &store,
        &mut conn,
        &input,
        &draft.token.unwrap(),
        &Job::default()
    )
    .is_err());
    assert_eq!(text(&conn, "SELECT address FROM households"), "手工修改");
    assert_eq!(integer(&conn, "SELECT count(*) FROM households"), 1);
    assert_eq!(integer(&conn, "SELECT count(*) FROM import_batches"), 1);
    assert_eq!(
        integer(&conn, "SELECT count(*) FROM import_batch_changes"),
        1
    );
    assert_eq!(integer(&conn, "SELECT count(*) FROM operation_logs"), 1);
}

#[test]
fn undo_rejects_references_and_keeps_other_rows_when_a_late_conflict_is_found() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let input = csv(Target::Residents, "编号,姓名\nA,甲\nB,乙");
    let draft = preview(&store, &mut conn, &input, &Job::default()).unwrap();
    let batch = commit(
        &store,
        &mut conn,
        &input,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let resident = text(
        &conn,
        "SELECT resident_id FROM resident_archive_aliases WHERE alias='A'",
    );
    let household = households::save(
        &conn,
        None,
        households::HouseholdInput {
            number: "T01".into(),
            name: "测试户".into(),
            address: "".into(),
            remarks: "".into(),
        },
    )
    .unwrap();
    conn.execute(
        "INSERT INTO household_members(id,household_id,resident_id,relationship,start_date)
        VALUES(?1,?2,?3,'head','2000-01-01')",
        params![id(), household, resident],
    )
    .unwrap();
    assert!(snapshots::undo(&mut conn, &store.import_snapshots, &batch)
        .unwrap_err()
        .contains("相关记录"));
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 2);
    assert_eq!(integer(&conn, "SELECT count(*) FROM resident_events"), 2);
    assert_eq!(
        text(&conn, "SELECT status FROM import_batches"),
        "committed"
    );
}

#[test]
fn duplicate_names_and_conflicting_identifiers_require_human_review() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let seed = csv(
        Target::Residents,
        "编号,姓名,身份证\nA,同名人员,990101198001013215\nB,其他人员,990101198001013207",
    );
    let draft = preview(&store, &mut conn, &seed, &Job::default()).unwrap();
    commit(
        &store,
        &mut conn,
        &seed,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let input = csv(Target::Residents,"编号,姓名,身份证,出生日期\nC,同名人员,,\nB,冲突,990101198001013215,\nD,新人员,,2022-02-31\nE,新人员乙,,1980/2/3\nE,重复编号,,");
    let draft = preview(&store, &mut conn, &input, &Job::default()).unwrap();
    assert_eq!(
        (
            draft.counts.duplicate,
            draft.counts.invalid,
            draft.counts.insert
        ),
        (3, 1, 1)
    );
    assert!(draft.token.is_none());
    assert!(commit(&store, &mut conn, &input, "fake", &Job::default()).is_err());
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 2);
}

#[test]
fn excel_sheet_coordinates_dates_and_formula_checks_and_xlsx_export() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let mut workbook = Workbook::new();
    workbook
        .add_worksheet()
        .set_name("说明")
        .unwrap()
        .write_string(0, 0, "请选择人员工作表")
        .unwrap();
    let sheet = workbook.add_worksheet();
    sheet.set_name("人员").unwrap();
    sheet
        .write_row(2, 1, ["编号", "姓名", "出生日期", "备注", "身份证"])
        .unwrap();
    sheet
        .write_string(3, 1, "00005")
        .unwrap()
        .write_string(3, 2, "测试日期")
        .unwrap()
        .write_datetime_with_format(
            3,
            3,
            ExcelDateTime::from_ymd(1984, 8, 7).unwrap(),
            &Format::new().set_num_format("yyyy-mm-dd"),
        )
        .unwrap()
        .write_string(3, 4, "=1+2")
        .unwrap()
        .write_string(3, 5, "99010119840807321X")
        .unwrap();
    sheet
        .write_number(4, 1, 23)
        .unwrap()
        .write_string(4, 2, "数字编号")
        .unwrap();
    sheet
        .write_string(5, 1, "00006")
        .unwrap()
        .write_formula(5, 2, "=\"测试公式\"")
        .unwrap();
    let bytes = workbook.save_to_buffer().unwrap();
    let original = work(Target::Residents, "人员.xlsx", &bytes, "人员");
    assert_eq!(original.source.sheets().unwrap(), ["说明", "人员"]);
    let draft = preview(&store, &mut conn, &original, &Job::default()).unwrap();
    assert_eq!((draft.counts.insert, draft.counts.invalid), (1, 2));
    assert_eq!(draft.rows[1].row, 5);
    assert_eq!(draft.rows[2].row, 6);
    assert!(draft.rows[2].detail.contains("公式"));
    let mut clean = Workbook::new();
    let clean_sheet = clean.add_worksheet();
    clean_sheet.set_name("人员").unwrap();
    clean_sheet
        .write_row(0, 0, ["编号", "姓名", "出生日期", "备注", "身份证"])
        .unwrap();
    clean_sheet
        .write_string(1, 0, "00005")
        .unwrap()
        .write_string(1, 1, "测试日期")
        .unwrap()
        .write_datetime_with_format(
            1,
            2,
            ExcelDateTime::from_ymd(1984, 8, 7).unwrap(),
            &Format::new().set_num_format("yyyy-mm-dd"),
        )
        .unwrap()
        .write_string(1, 3, "=1+2")
        .unwrap()
        .write_string(1, 4, "99010119840807321X")
        .unwrap();
    let clean_work = work(
        Target::Residents,
        "人员.xlsx",
        &clean.save_to_buffer().unwrap(),
        "人员",
    );
    let draft = preview(&store, &mut conn, &clean_work, &Job::default()).unwrap();
    commit(
        &store,
        &mut conn,
        &clean_work,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        text(&conn, "SELECT birth_date FROM residents"),
        "1984-08-07"
    );
    assert!(export(&conn, Target::Residents, vec!["id_number".into()], "").is_err());
    let output = export(
        &conn,
        Target::Residents,
        vec!["archive_no".into(), "remarks".into()],
        "00005",
    )
    .unwrap();
    let mut xlsx = Xlsx::new(Cursor::new(output)).unwrap();
    let cells = xlsx.worksheet_range("村民档案").unwrap();
    assert_eq!(cells[(0, 0)], Data::String("个人档案编号".into()));
    assert_eq!(cells[(1, 0)], Data::String("LBC-0001".into()));
    assert_eq!(cells[(1, 1)], Data::String("=1+2".into()));
    assert!(xlsx.worksheet_formula("村民档案").unwrap().is_empty());
}

#[test]
fn cancelled_import_leaves_database_and_batch_log_empty() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let input = csv(Target::Households, "编号,家庭名称\nH1,取消测试户");
    let draft = preview(&store, &mut conn, &input, &Job::default()).unwrap();
    let cancelled = Job::default();
    cancelled.cancel_fixture();
    assert!(
        commit(&store, &mut conn, &input, &draft.token.unwrap(), &cancelled)
            .unwrap_err()
            .contains("已取消")
    );
    assert_eq!(integer(&conn, "SELECT count(*) FROM households"), 0);
    assert_eq!(integer(&conn, "SELECT count(*) FROM import_batches"), 0);
    assert_eq!(integer(&conn, "SELECT count(*) FROM operation_logs"), 0);
}

#[test]
fn sparse_workbook_fails_before_expanding_a_dense_range() {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "编号").unwrap();
    sheet.write_string(100_000, 900, "远处单元格").unwrap();
    let source = Source::new(
        "边界.xlsx".into(),
        STANDARD.encode(workbook.save_to_buffer().unwrap()),
    )
    .unwrap();
    assert!(source
        .worksheet("Sheet1", &[], None)
        .err()
        .unwrap()
        .contains("10,000"));
}

#[test]
fn xlsx_without_archive_numbers_imports_and_matches_by_id_without_merging_names() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet
        .write_row(0, 0, ["序号", "登记姓名", "公民身份号码", "手机号码"])
        .unwrap();
    sheet.write(1, 0, 1).unwrap();
    sheet
        .write_row(1, 1, ["合成无编号", "990101198001013215", "18800001234"])
        .unwrap();
    let bytes = book.save_to_buffer().unwrap();
    let roster = work(Target::Residents, "名册.xlsx", &bytes, "Sheet1");
    assert!(!roster.mapping.contains_key("archive_no"));
    let draft = preview(&store, &mut conn, &roster, &Job::default()).unwrap();
    assert_eq!(draft.counts.insert, 1);
    let number = draft.rows[0].number.clone();
    assert_eq!(number, "LBC-0001");
    assert_eq!(integer(&conn, "SELECT count(*) FROM residents"), 0);
    commit(
        &store,
        &mut conn,
        &roster,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(text(&conn, "SELECT archive_no FROM residents"), number);
    let update = csv(
        Target::Residents,
        "登记姓名,身份证号,住址\n合成无编号,990101198001013215,合成更新地址",
    );
    let draft = preview(&store, &mut conn, &update, &Job::default()).unwrap();
    assert_eq!(draft.counts.update, 1);
    commit(
        &store,
        &mut conn,
        &update,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(text(&conn, "SELECT archive_no FROM residents"), number);
    assert_eq!(
        text(&conn, "SELECT current_address FROM residents"),
        "合成更新地址"
    );
    let same_name = csv(Target::Residents, "姓名\n合成无编号");
    let draft = preview(&store, &mut conn, &same_name, &Job::default()).unwrap();
    assert_eq!(draft.counts.duplicate, 1);
    assert!(draft.token.is_none());
}

#[test]
fn same_names_import_separately_only_with_distinct_identity_keys() {
    let (_dir, store) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let distinguished=csv(Target::Residents,
        "档案编号,登记姓名,公民身份号码\nR-1,合成同名,990101198001013215\nR-2,合成同名,990101198001013223");
    let draft = preview(&store, &mut conn, &distinguished, &Job::default()).unwrap();
    assert_eq!(draft.counts.insert, 2);
    commit(
        &store,
        &mut conn,
        &distinguished,
        &draft.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        integer(
            &conn,
            "SELECT count(DISTINCT id_number_hmac) FROM residents"
        ),
        2
    );
    let unfamiliar = csv(
        Target::Residents,
        "姓名,身份证\n合成同名,990101198001013231",
    );
    let draft = preview(&store, &mut conn, &unfamiliar, &Job::default()).unwrap();
    assert_eq!(draft.counts.insert, 1);
    let ambiguous = csv(Target::Residents, "档案编号,姓名\nR-3,合成同名");
    let draft = preview(&store, &mut conn, &ambiguous, &Job::default()).unwrap();
    assert_eq!(draft.counts.duplicate, 1);
    assert!(draft.token.is_none());
    for roster in [
        "姓名,身份证\n另外同名,990101198001013258\n另外同名,",
        "姓名,身份证\n另外同名,\n另外同名,990101198001013258",
    ] {
        let draft = preview(
            &store,
            &mut conn,
            &csv(Target::Residents, roster),
            &Job::default(),
        )
        .unwrap();
        assert_eq!(draft.counts.duplicate, 1);
        assert!(draft.token.is_none());
    }
}

#[test]
fn lbc_import_preview_commit_undo_and_limit() {
    use crate::population::archive_numbers as codes;
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let residents = csv(
        Target::Residents,
        "档案编号,姓名\nOLD-2,合成人甲\nOLD-3,合成人乙",
    );
    let manual_batch = csv(Target::Residents, "姓名\n合成人丙");
    let draft = preview(&store, &mut conn, &residents, &Job::default()).unwrap();
    assert_eq!(
        draft
            .rows
            .iter()
            .map(|r| r.number.as_str())
            .collect::<Vec<_>>(),
        ["LBC-0001", "LBC-0002"]
    );
    assert_eq!(codes::last_issued(&conn).unwrap(), 0);
    let single = preview(&store, &mut conn, &manual_batch, &Job::default()).unwrap();
    commit(
        &store,
        &mut conn,
        &manual_batch,
        single.token.as_deref().unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert!(commit(
        &store,
        &mut conn,
        &residents,
        draft.token.as_deref().unwrap(),
        &Job::default()
    )
    .is_err());
    let next = preview(&store, &mut conn, &residents, &Job::default()).unwrap();
    assert_eq!(
        next.rows
            .iter()
            .map(|r| r.number.as_str())
            .collect::<Vec<_>>(),
        ["LBC-0002", "LBC-0003"]
    );
    let batch = commit(
        &store,
        &mut conn,
        &residents,
        next.token.as_deref().unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        codes::resolve(&conn, "OLD-2").unwrap(),
        codes::resolve(&conn, "LBC-0002").unwrap()
    );
    assert_eq!(
        preview(&store, &mut conn, &residents, &Job::default())
            .unwrap()
            .counts
            .unchanged,
        2
    );
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert!(codes::resolve(&conn, "OLD-2").unwrap().is_none());
    assert_eq!(codes::last_issued(&conn).unwrap(), 3);
    assert_eq!(
        preview(&store, &mut conn, &residents, &Job::default())
            .unwrap()
            .rows[0]
            .number,
        "LBC-0004"
    );
    conn.execute("UPDATE resident_archive_sequence SET last_issued=9998", [])
        .unwrap();
    let end = csv(Target::Residents, "档案编号,姓名\n,合成末位\n,合成超额");
    let checked = preview(&store, &mut conn, &end, &Job::default()).unwrap();
    assert_eq!(checked.rows[0].number, "LBC-9999");
    assert_eq!(checked.rows[1].detail, codes::EXHAUSTED);
    assert!(checked.token.is_none());
    assert_eq!(codes::last_issued(&conn).unwrap(), 9998);
}
