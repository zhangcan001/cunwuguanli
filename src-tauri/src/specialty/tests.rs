mod collective;

use super::*;
use crate::{
    spreadsheet::{jobs::Job, snapshots},
    storage::LocalStorage,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use calamine::{Reader, Xlsx};
use records::Filter;
use std::io::Cursor;
use transfer::{Request, Work};

fn fixture() -> (tempfile::TempDir, LocalStorage, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let person = id();
    let family = id();
    {
        let c = store.connection.lock().unwrap();
        c.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P3-R01','合成专项居民')",
            [&person],
        )
        .unwrap();
        c.execute("INSERT INTO households(id,household_no,household_name) VALUES(?1,'P3-H01','合成专项家庭')", [&family]).unwrap();
    }
    (dir, store, person, family)
}

fn csv(key: &str, headers: &[&str], rows: &[&[&str]]) -> Work {
    let mut buffer = csv::Writer::from_writer(Vec::new());
    buffer.write_record(headers).unwrap();
    for row in rows {
        buffer.write_record(*row).unwrap();
    }
    Work::parse(Request {
        table: key.into(),
        name: "合成.csv".into(),
        data: STANDARD.encode(buffer.into_inner().unwrap()),
        sheet: "CSV".into(),
        header_range: None,
        mapping: None,
    })
    .unwrap()
}

#[test]
fn p10_party_fee_identical_replays_and_conflicting_updates_need_the_record_id() {
    let (_dir,store,_,_)=fixture();
    let mut conn=store.connection.lock().unwrap();
    round_trip(&store,&mut conn,"party_branches",&["支部编号","支部名称","支部状态"],&["P3-D01","合成支部","正常"]);
    round_trip(&store,&mut conn,"party_profiles",&["个人档案","党员编号","所属支部","组织状态"],&["P3-R01","000001","P3-D01","正式党员"]);
    let headers=["个人档案","年度","月份","应缴（元）","实缴（元）","缴费日期"];
    let data=csv("party_fee_records",&headers,&[&["P3-R01","2026","12","13","5","2026-12-01"]]);
    let first=transfer::preview(&store,&mut conn,&data,&Job::default()).unwrap();
    assert_eq!(first.inserted,1,"{}",serde_json::to_string(&first.rows).unwrap());
    transfer::commit(&store,&mut conn,&data,&first.token.unwrap(),&Job::default()).unwrap();
    let same=transfer::preview(&store,&mut conn,&data,&Job::default()).unwrap();
    assert_eq!(same.unchanged,1);
    let differing=csv("party_fee_records",&headers,&[&["P3-R01","2026","12","13","6","2026-12-01"]]);
    let conflict=transfer::preview(&store,&mut conn,&differing,&Job::default()).unwrap();
    assert!(conflict.token.is_none());
    assert!(serde_json::to_string(&conflict.rows).unwrap().contains("原记录编号"));
    let key=conn.query_row("SELECT id FROM party_fee_records",[],|row|row.get::<_,String>(0)).unwrap();
    let correction=csv("party_fee_records",&["记录编号","实缴（元）"],&[&[&key,"6"]]);
    let corrected=transfer::preview(&store,&mut conn,&correction,&Job::default()).unwrap();
    assert_eq!(corrected.updated,1);
    transfer::commit(&store,&mut conn,&correction,&corrected.token.unwrap(),&Job::default()).unwrap();
    assert_eq!(scalar(&conn,"SELECT paid_cents FROM party_fee_records"),600);
}

fn set_fixture_roster_card(conn: &Connection, store: &LocalStorage, person: &str, card: &str) {
    let fingerprint = crate::population::residents::fingerprint(&store.population_keys, "id", card);
    let encrypted = crate::security::seal(
        &store.population_keys.fields,
        card.as_bytes(),
        format!("resident/v1/{person}/id").as_bytes(),
    )
    .unwrap();
    conn.execute(
        "UPDATE residents SET id_number_enc=?1,id_number_hmac=?2 WHERE id=?3",
        params![encrypted, fingerprint, person],
    )
    .unwrap();
}

#[test]
fn roster_import_matches_existing_residents_by_exact_identity() {
    const CARD: &str = "990101198001013215";
    let (_dir, store, person, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    set_fixture_roster_card(&conn, &store, &person, CARD);
    conn.execute(
        "INSERT INTO residents(id,archive_no,name) VALUES(?1,'P3-R02','合成专项居民')",
        [id()],
    )
    .unwrap();
    let mut xlsx = rust_xlsxwriter::Workbook::new();
    let sheet = xlsx.add_worksheet();
    sheet
        .write_string(0, 0, "合成党员名册，不含真实人员")
        .unwrap();
    sheet
        .write_row(
            3,
            0,
            [
                "序号",
                "姓名",
                "性别",
                "民族",
                "出生年月",
                "身份证号",
                "联系电话",
                "入党时间",
                "组织状态",
            ],
        )
        .unwrap();
    sheet
        .write_row(
            4,
            0,
            [
                "1",
                "合成专项居民",
                "男",
                "",
                "1980年1月",
                CARD,
                "",
                "2001年7月1日",
                "正式党员",
            ],
        )
        .unwrap();
    let sheet_name = sheet.name();
    let valid = Work::parse(Request {
        table: "party_profiles".into(),
        name: "合成党员名册.xlsx".into(),
        data: STANDARD.encode(xlsx.save_to_buffer().unwrap()),
        sheet: sheet_name,
        header_range: None,
        mapping: None,
    })
    .unwrap();
    let preview = transfer::preview(&store, &mut conn, &valid, &Job::default()).unwrap();
    assert_eq!(
        preview.inserted,
        1,
        "{}",
        serde_json::to_string(&preview.rows).unwrap()
    );
    assert_eq!(scalar(&conn, "SELECT count(*) FROM party_profiles"), 0);
    transfer::commit(
        &store,
        &mut conn,
        &valid,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let (resident, date): (String, String) = conn
        .query_row(
            "SELECT resident_id,joined_date FROM party_profiles",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(resident, person);
    assert_eq!(date, "2001-07-01");
    assert_eq!(scalar(&conn, "SELECT count(*) FROM residents"), 2);
    let same = transfer::preview(&store, &mut conn, &valid, &Job::default()).unwrap();
    assert_eq!(same.unchanged, 1);
    assert!(same.token.is_none());
    let different = csv(
        "party_profiles",
        &["姓名", "身份证号", "入党时间", "组织状态"],
        &[&["合成专项居民", CARD, "2002-07-01", "正式党员"]],
    );
    let conflict = transfer::preview(&store, &mut conn, &different, &Job::default()).unwrap();
    assert_eq!(conflict.invalid, 1);
    assert!(conflict.token.is_none());
    assert!(serde_json::to_string(&conflict.rows)
        .unwrap()
        .contains("原记录编号"));

    let unsafe_rows = csv(
        "party_profiles",
        &["姓名", "公民身份号码", "个人档案编号", "组织状态"],
        &[
            &["其他姓名", CARD, "", "正式党员"],
            &["合成专项居民", CARD, "P3-R02", "正式党员"],
            &["合成专项居民", "99010119800101321X", "", "正式党员"],
            &["合成专项居民", "990101198001013207", "", "正式党员"],
            &["合成专项居民", "", "", "正式党员"],
        ],
    );
    let rejected = transfer::preview(&store, &mut conn, &unsafe_rows, &Job::default()).unwrap();
    assert_eq!(rejected.invalid, 5);
    assert!(rejected.token.is_none());
    let messages = serde_json::to_string(&rejected.rows).unwrap();
    for reason in ["姓名与", "指向不同", "校验码", "未关联", "不能仅凭姓名"] {
        assert!(messages.contains(reason), "{messages}");
    }
    assert!(!messages.contains(CARD));
    assert_eq!(scalar(&conn, "SELECT count(*) FROM party_profiles"), 1);
}

#[test]
fn roster_identity_columns_support_only_the_existing_specialty_rosters() {
    const CARD: &str = "990101198001013215";
    let (_dir, store, person, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    set_fixture_roster_card(&conn, &store, &person, CARD);
    round_trip(
        &store,
        &mut conn,
        "election_batches",
        &["届次编号", "选举届次", "选举类型", "届次状态"],
        &["DEMO-ELECT", "合成选举", "合成", "登记中"],
    );
    for (table, headers, cells) in [
        (
            "voter_registrations",
            &["选民姓名", "身份证号码", "所属届次", "资格状态", "登记状态"][..],
            &["合成专项居民", CARD, "DEMO-ELECT", "待核实", "待登记"][..],
        ),
        (
            "women_org_members",
            &["姓名", "居民身份证号码", "职务", "任期开始", "任期状态"][..],
            &["合成专项居民", CARD, "合成成员", "2026-01-01", "在任"][..],
        ),
    ] {
        let work = csv(table, headers, &[cells]);
        let preview = transfer::preview(&store, &mut conn, &work, &Job::default()).unwrap();
        assert_eq!(
            preview.inserted,
            1,
            "{}",
            serde_json::to_string(&preview.rows).unwrap()
        );
        transfer::commit(
            &store,
            &mut conn,
            &work,
            &preview.token.unwrap(),
            &Job::default(),
        )
        .unwrap();
        let actual: String = conn
            .query_row(&format!("SELECT resident_id FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(actual, person);
        let same = transfer::preview(&store, &mut conn, &work, &Job::default()).unwrap();
        assert_eq!(same.unchanged, 1, "{table}");
        assert!(same.token.is_none());
    }
    // A numeric cell may already have lost precision even if its display looks like an ID.
    let mut xlsx = rust_xlsxwriter::Workbook::new();
    let sheet = xlsx.add_worksheet();
    sheet
        .write_row(0, 0, ["姓名", "身份证号", "组织状态"])
        .unwrap();
    sheet.write_string(1, 0, "合成专项居民").unwrap();
    sheet.write_number(1, 1, 990101198001013215f64).unwrap();
    sheet.write_string(1, 2, "正式党员").unwrap();
    let sheet_name = sheet.name();
    let work = Work::parse(Request {
        table: "party_profiles".into(),
        name: "合成数字证件.xlsx".into(),
        data: STANDARD.encode(xlsx.save_to_buffer().unwrap()),
        sheet: sheet_name,
        header_range: None,
        mapping: None,
    })
    .unwrap();
    let rejected = transfer::preview(&store, &mut conn, &work, &Job::default()).unwrap();
    assert_eq!(rejected.invalid, 1);
    assert!(rejected.token.is_none());
    assert!(serde_json::to_string(&rejected.rows)
        .unwrap()
        .contains("文本"));
}

fn scalar(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn round_trip(
    store: &LocalStorage,
    conn: &mut Connection,
    key: &str,
    headers: &[&str],
    row: &[&str],
) -> String {
    let source = csv(key, headers, &[row]);
    let preview = transfer::preview(store, conn, &source, &Job::default()).unwrap();
    assert_eq!(
        preview.inserted,
        1,
        "{key}: {}",
        serde_json::to_string(&preview.rows).unwrap()
    );
    assert_eq!(preview.invalid, 0);
    transfer::commit(
        store,
        conn,
        &source,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let table = catalog::find(key).unwrap();
    let page = records::list(conn, table, &Filter::default(), 0).unwrap();
    assert_eq!(page.total, 1, "{key}");
    let row_id = page.rows[0].id.clone();
    let encoded = transfer::export(conn, table, &Filter::default()).unwrap();
    let mut workbook = Xlsx::new(Cursor::new(STANDARD.decode(&encoded).unwrap())).unwrap();
    let range = workbook.worksheet_range(table.label).unwrap();
    assert_eq!(range.height(), 2);
    assert_eq!(range[(1, 0)].to_string(), row_id);
    assert!(table
        .fields
        .iter()
        .filter(|field| matches!(field.kind, Kind::Private))
        .all(|field| !range
            .rows()
            .next()
            .unwrap()
            .iter()
            .any(|cell| cell.to_string() == field.label)));
    let replay = Work::parse(Request {
        table: key.into(),
        name: "重开导出.xlsx".into(),
        sheet: table.label.into(),
        data: encoded,
        header_range: None,
        mapping: None,
    })
    .unwrap();
    let replay = transfer::preview(store, conn, &replay, &Job::default()).unwrap();
    assert_eq!(
        replay.unchanged,
        1,
        "{key}: {}",
        serde_json::to_string(&replay.rows).unwrap()
    );
    assert!(replay.token.is_none());
    row_id
}

#[test]
fn all_specialty_tables_import_export_and_roundtrip_without_private_columns() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    edit_category(&conn, "test", "合成类别", true).unwrap();
    let civil = round_trip(
        &store,
        &mut conn,
        "civil_affairs_cases",
        &["个人档案", "对象类别", "政策或项目", "认定状态"],
        &["P3-R01", "合成类别", "合成补助", "有效"],
    );
    round_trip(
        &store,
        &mut conn,
        "civil_affairs_reviews",
        &["民政对象", "复核日期", "复核结果"],
        &[&civil, "2026-03-01", "已复核"],
    );
    round_trip(
        &store,
        &mut conn,
        "civil_affairs_support_records",
        &["民政对象", "帮扶类型", "帮扶日期", "补助金额（元）"],
        &[&civil, "服务", "2026-03-02", "20.05"],
    );
    round_trip(
        &store,
        &mut conn,
        "party_branches",
        &["支部编号", "支部名称", "支部状态"],
        &["P3-D01", "合成支部", "正常"],
    );
    round_trip(
        &store,
        &mut conn,
        "party_profiles",
        &["个人档案", "党员编号", "所属支部", "组织状态"],
        &["P3-R01", "000001", "P3-D01", "正式党员"],
    );
    round_trip(
        &store,
        &mut conn,
        "party_fee_records",
        &[
            "个人档案",
            "年度",
            "月份",
            "应缴（元）",
            "实缴（元）",
            "缴费日期",
        ],
        &["P3-R01", "2026", "3", "10.25", "5.15", "2026-03-03"],
    );
    let activity = round_trip(
        &store,
        &mut conn,
        "party_activities",
        &["活动名称", "活动类型", "活动日期"],
        &["合成党建", "学习", "2026-03-03"],
    );
    round_trip(
        &store,
        &mut conn,
        "party_activity_members",
        &["党建活动", "个人档案", "参与状态"],
        &[&activity, "P3-R01", "已参加"],
    );
    round_trip(
        &store,
        &mut conn,
        "women_org_members",
        &["个人档案", "职务", "任期开始", "任期状态"],
        &["P3-R01", "委员", "2024-01-01", "在任"],
    );
    round_trip(
        &store,
        &mut conn,
        "women_service_records",
        &[
            "家庭档案",
            "服务类别",
            "服务日期",
            "服务状态",
            "必要办理说明",
        ],
        &["P3-H01", "关爱", "2026-03-04", "已完成", "合成敏感说明"],
    );
    let women_activity = round_trip(
        &store,
        &mut conn,
        "women_activities",
        &["活动名称", "活动类型", "活动日期"],
        &["合成妇联活动", "宣讲", "2026-03-03"],
    );
    round_trip(
        &store,
        &mut conn,
        "women_activity_members",
        &["妇联活动", "个人档案", "参与状态"],
        &[&women_activity, "P3-R01", "已参加"],
    );
    let election = round_trip(
        &store,
        &mut conn,
        "election_batches",
        &["届次编号", "选举届次", "选举类型", "届次状态"],
        &["P3-X01", "合成届次", "合成选举", "登记中"],
    );
    let voter = round_trip(
        &store,
        &mut conn,
        "voter_registrations",
        &["所属届次", "个人档案", "资格状态", "登记状态", "登记日期"],
        &["P3-X01", "P3-R01", "具备资格", "已登记", "2026-03-01"],
    );
    round_trip(
        &store,
        &mut conn,
        "voter_review_records",
        &["选民登记", "办理类型", "办理日期", "异议或核实内容"],
        &[&voter, "异议处理", "2026-03-05", "合成异议信息"],
    );
    round_trip(
        &store,
        &mut conn,
        "family_service_records",
        &["家庭档案", "服务类别", "服务日期", "服务状态"],
        &["P3-H01", "村级业务", "2026-03-03", "进行中"],
    );
    round_trip(
        &store,
        &mut conn,
        "health_service_records",
        &[
            "个人档案",
            "服务类别",
            "服务日期",
            "村级服务结果",
            "下次随访",
            "服务状态",
        ],
        &[
            "P3-R01",
            "卫生宣教",
            "2026-03-03",
            "合成敏感文字",
            "2026-04-04",
            "已完成",
        ],
    );
    let project = round_trip(
        &store,
        &mut conn,
        "collection_projects",
        &["项目名称", "年度", "主体类型", "默认应缴（元）", "项目状态"],
        &["合成项目", "2026", "家庭", "100.05", "进行中"],
    );
    let collection = round_trip(
        &store,
        &mut conn,
        "collection_records",
        &["收缴项目", "家庭档案", "实缴（元）", "缴费日期", "收据号"],
        &[&project, "P3-H01", "33.37", "2026-03-04", "P3-S01"],
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT count(*) FROM import_batches WHERE status='committed'"
        ),
        catalog::TABLES.len() as i64
    );
    assert_eq!(
        scalar(&conn, "SELECT unpaid_cents FROM collection_balances"),
        6668
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT count(*) FROM collection_balances WHERE payment_status='partial'"
        ),
        1
    );
    let list = records::print_sheet(&conn, "election_batches", &election).unwrap();
    assert_eq!(
        list.rows,
        vec![vec!["P3-R01", "合成专项居民", "2026-03-01"]]
    );
    let receipt = records::print_sheet(&conn, "collection_records", &collection).unwrap();
    assert_eq!(receipt.rows[0][3], "33.37");
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );
}

#[test]
fn specialty_edit_archive_and_duplicate_rules_preserve_relations_and_years() {
    let (_dir, store, person, family) = fixture();
    let conn = store.connection.lock().unwrap();
    let input = |items: &[(&str, &str)]| -> Input {
        items
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    };
    let collection = catalog::find("collection_projects").unwrap();
    let args = input(&[
        ("name", "合成项目"),
        ("year", "2025"),
        ("subject_type", "resident"),
        ("standard_cents", "123.45"),
        ("status", "active"),
    ]);
    let project = records::save(&conn, collection, None, &args, None).unwrap();
    let row = records::detail(&conn, collection, &project).unwrap();
    let payment = catalog::find("collection_records").unwrap();
    assert!(records::save(
        &conn,
        payment,
        None,
        &input(&[("project_id", &project), ("household_id", &family)]),
        None
    )
    .is_err());
    let args = input(&[("project_id", &project), ("resident_id", &person)]);
    let payment_id = records::save(&conn, payment, None, &args, None).unwrap();
    assert!(records::save(&conn, payment, None, &args, None).is_err());
    assert!(records::archive(&conn, collection, &project, &row.revision)
        .unwrap_err()
        .contains("引用"));
    assert!(records::save(
        &conn,
        collection,
        Some((&project, &row.revision)),
        &input(&[("year", "2026")]),
        None
    )
    .unwrap_err()
    .contains("历史"));
    let saved = records::detail(&conn, payment, &payment_id).unwrap();
    let next_year = records::save(
        &conn,
        collection,
        None,
        &input(&[
            ("name", "合成项目"),
            ("year", "2026"),
            ("subject_type", "resident"),
            ("standard_cents", "123.45"),
            ("status", "active"),
        ]),
        None,
    )
    .unwrap();
    let result = records::save(
        &conn,
        payment,
        Some((&payment_id, &saved.revision)),
        &input(&[("project_id", &next_year)]),
        None,
    );
    assert!(result.unwrap_err().contains("固定"));
    assert_eq!(saved.values["due_cents"], "123.45");
    assert!(records::save(
        &conn,
        payment,
        Some((&payment_id, &saved.revision)),
        &input(&[("paid_cents", "10.01")]),
        None
    )
    .is_err());
    records::save(
        &conn,
        payment,
        Some((&payment_id, &saved.revision)),
        &input(&[
            ("paid_cents", "10.01"),
            ("payment_date", "2025-03-01"),
            ("receipt_no", "P3-RCT"),
        ]),
        None,
    )
    .unwrap();
    assert!(records::archive(&conn, payment, &payment_id, &saved.revision).is_err());
    assert_eq!(
        scalar(&conn, "SELECT unpaid_cents FROM collection_balances"),
        11344
    );
    let updated = records::detail(&conn, payment, &payment_id).unwrap();
    records::archive(&conn, payment, &payment_id, &updated.revision).unwrap();
    let archived = Filter {
        archived: true,
        ..Filter::default()
    };
    assert_eq!(
        records::list(&conn, payment, &archived, 0).unwrap().total,
        1
    );
    records::archive(&conn, collection, &project, &row.revision).unwrap();
    let branches = catalog::find("party_branches").unwrap();
    let a = records::save(
        &conn,
        branches,
        None,
        &input(&[
            ("branch_no", "A"),
            ("name", "合成甲支部"),
            ("status", "active"),
        ]),
        None,
    )
    .unwrap();
    let b = records::save(
        &conn,
        branches,
        None,
        &input(&[
            ("branch_no", "B"),
            ("name", "合成乙支部"),
            ("status", "active"),
            ("parent_branch_id", &a),
        ]),
        None,
    )
    .unwrap();
    let a_row = records::detail(&conn, branches, &a).unwrap();
    assert!(records::save(
        &conn,
        branches,
        Some((&a, &a_row.revision)),
        &input(&[("parent_branch_id", &b)]),
        None
    )
    .unwrap_err()
    .contains("循环"));
}

#[test]
fn mixed_batches_rollback_and_authenticated_undo_restore_only_unchanged_sources() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let table = catalog::find("election_batches").unwrap();
    let record = round_trip(
        &store,
        &mut conn,
        table.key,
        &["届次编号", "选举届次", "选举类型", "届次状态"],
        &["P3-A", "旧届次", "合成", "登记中"],
    );
    let source = csv(
        table.key,
        &["记录编号", "届次编号", "选举届次", "选举类型", "届次状态"],
        &[
            &[&record, "P3-A", "新届次", "合成", "已结束"],
            &["", "P3-B", "另一届次", "合成", "筹备中"],
        ],
    );
    let first = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    assert_eq!((first.updated, first.inserted), (1, 1));
    conn.execute_batch(
        "CREATE TEMP TRIGGER p3_fail BEFORE INSERT ON election_batches
        WHEN NEW.batch_no='P3-B' AND NEW.source_import_batch_id IS NOT NULL
        BEGIN SELECT RAISE(ABORT,'fixture'); END;",
    )
    .unwrap();
    let token = first.token.unwrap();
    assert!(transfer::commit(&store, &mut conn, &source, &token, &Job::default()).is_err());
    assert_eq!(scalar(&conn, "SELECT count(*) FROM election_batches"), 1);
    assert_eq!(
        records::detail(&conn, table, &record).unwrap().values["name"],
        "旧届次"
    );
    conn.execute_batch("DROP TRIGGER p3_fail").unwrap();
    let batch = transfer::commit(&store, &mut conn, &source, &token, &Job::default()).unwrap();
    assert_eq!(
        records::detail(&conn, table, &record).unwrap().values["name"],
        "新届次"
    );
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert_eq!(scalar(&conn, "SELECT count(*) FROM election_batches"), 1);
    assert_eq!(
        records::detail(&conn, table, &record).unwrap().values["name"],
        "旧届次"
    );

    let new_token = transfer::preview(&store, &mut conn, &source, &Job::default())
        .unwrap()
        .token
        .unwrap();
    let batch = transfer::commit(&store, &mut conn, &source, &new_token, &Job::default()).unwrap();
    conn.execute(
        "UPDATE election_batches SET name='后续修改' WHERE id=?1",
        [&record],
    )
    .unwrap();
    assert!(snapshots::undo(&mut conn, &store.import_snapshots, &batch)
        .unwrap_err()
        .contains("变动"));
    assert_eq!(scalar(&conn, "SELECT count(*) FROM election_batches"), 2);
    assert_eq!(
        records::detail(&conn, table, &record).unwrap().values["name"],
        "后续修改"
    );
}


#[test]
fn restored_voter_requires_qualifications_and_keeps_original_identity() {
    let (_dir, store, person, _) = fixture();
    let conn = store.connection.lock().unwrap();
    let input = |pairs: &[(&str, &str)]| -> Input {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    };
    let batch = records::save(&conn, catalog::find("election_batches").unwrap(), None, &input(&[
        ("batch_no", "V3-TEST"), ("name", "合成复验届次"), ("election_type", "测试"), ("status", "open"),
    ]), None).unwrap();
    let table = catalog::find("voter_registrations").unwrap();
    let mut values = input(&[
        ("batch_id", &batch), ("resident_id", &person), ("qualification_status", "pending"),
        ("registration_status", "registered"), ("registration_date", "2026-03-01"),
    ]);
    assert!(records::save(&conn, table, None, &values, None).unwrap_err().contains("资格"));
    values.insert("qualification_status".into(), "eligible".into());
    let key = records::save(&conn, table, None, &values, None).unwrap();
    let active = records::detail(&conn, table, &key).unwrap();
    records::archive(&conn, table, &key, &active.revision).unwrap();
    let archived = records::detail(&conn, table, &key).unwrap();
    assert!(records::restore(&conn, table, (&key, &active.revision), &Input::new()).is_err());
    assert!(records::restore(&conn, table, (&key, &archived.revision), &input(&[
        ("qualification_status", "ineligible"),
    ])).unwrap_err().contains("资格"));
    assert_eq!(records::restore(&conn, table, (&key, &archived.revision), &Input::new()).unwrap(), key);
    assert!(!records::detail(&conn, table, &key).unwrap().archived);
    assert_eq!(scalar(&conn, "SELECT count(*) FROM voter_registrations"), 1);
    assert_eq!(records::print_sheet(&conn, "election_batches", &batch).unwrap().rows.len(), 1);
}

#[test]
fn numeric_export_keeps_identifiers_and_large_precise_values_as_text() {
    use calamine::Data;
    let encoded = transfer::workbook(
        "数值核对",
        &["凭证号", "金额", "超精度值"],
        &[1, 2],
        [vec!["0007".into(), "123.45".into(), "123456789012345.12".into()]],
    ).unwrap();
    let mut book = Xlsx::new(Cursor::new(STANDARD.decode(&encoded).unwrap())).unwrap();
    let range = book.worksheet_range("数值核对").unwrap();
    assert_eq!(range[(1, 0)], Data::String("0007".into()));
    assert_eq!(range[(1, 1)], Data::Float(123.45));
    assert_eq!(range[(1, 2)], Data::String("123456789012345.12".into()));
}
