use super::*;
use std::collections::BTreeMap;

fn fields(data: &[(&str, &str)]) -> Input {
    data.iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn all_collective_tables_round_trip_and_keep_required_private_notes_in_database() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "land_parcels",
            &[
                "地块编号",
                "地块名称",
                "地块位置",
                "土地类型",
                "面积（㎡）",
                "地块状态",
            ],
            &["00041", "合成北地", "村北", "耕地", "12.345", "在册"],
        ),
        (
            "land_contracts",
            &[
                "合同编号",
                "所属地块",
                "合同类型",
                "家庭档案",
                "合同开始",
                "合同截止",
                "合同金额（元）",
                "合同状态",
            ],
            &[
                "TD-01",
                "00041",
                "流转",
                "P3-H01",
                "2026-01-01",
                "2028-09-10",
                "100.03",
                "履行中",
            ],
        ),
        (
            "homestead_records",
            &[
                "宅基地编号",
                "个人档案",
                "宅基地位置",
                "面积（㎡）",
                "宅基地状态",
            ],
            &["ZD-01", "P3-R01", "合成住址", "5.001", "在册"],
        ),
        (
            "collective_fund_records",
            &[
                "发生日期",
                "收支方向",
                "收支类别",
                "收支摘要",
                "金额（元）",
                "凭证号",
                "经办人档案",
            ],
            &[
                "2026-02-01",
                "收入",
                "租金",
                "合成会计凭证",
                "230.99",
                "000001",
                "P3-R01",
            ],
        ),
        (
            "collective_assets",
            &[
                "资产编号",
                "资产名称",
                "资产类型",
                "资产原值（元）",
                "资产状态",
            ],
            &["ZC-01", "合成设备", "设备", "9520.25", "在册"],
        ),
        (
            "collective_resources",
            &[
                "资源编号",
                "资源名称",
                "资源类型",
                "数量",
                "数量单位",
                "资源状态",
            ],
            &["ZY-01", "合成材料", "材料", "7.050", "吨", "在册"],
        ),
        (
            "collective_contracts",
            &[
                "合同编号",
                "合同名称",
                "合同类型",
                "合同对方",
                "合同金额（元）",
                "合同开始",
                "合同状态",
            ],
            &[
                "HT-01",
                "合成租用合同",
                "租赁",
                "合成经营户",
                "200.03",
                "2026-01-01",
                "履行中",
            ],
        ),
        (
            "collective_contract_links",
            &["三资合同", "关联资产"],
            &["HT-01", "ZC-01"],
        ),
        (
            "governance_areas",
            &["区域编号", "区域名称", "责任人档案", "区域状态"],
            &["QY-01", "合成巡查范围", "P3-R01", "在册"],
        ),
        (
            "governance_events",
            &[
                "事件编号",
                "事件标题",
                "事件类别",
                "责任区域",
                "受理日期",
                "办理状态",
                "事件说明",
            ],
            &[
                "SJ-01",
                "合成村务事项",
                "道路维护",
                "QY-01",
                "2026-02-01",
                "进行中",
                "合成事件私密资料",
            ],
        ),
        (
            "governance_event_updates",
            &["关联事件", "处理日期", "处理环节", "处理记录"],
            &["SJ-01", "2026-02-02", "现场核查", "合成仅本机处理记录"],
        ),
        (
            "visit_records",
            &["家庭档案", "走访日期", "走访人档案", "走访内容"],
            &["P3-H01", "2026-02-02", "P3-R01", "合成走访详情"],
        ),
        (
            "mediation_cases",
            &[
                "调解编号",
                "来源事件",
                "纠纷类别",
                "受理日期",
                "纠纷说明",
                "计划回访日期",
                "调解状态",
            ],
            &[
                "TJ-01",
                "SJ-01",
                "合成财产纠纷",
                "2026-02-02",
                "合成仅本机纠纷说明",
                "2026-02-28",
                "进行中",
            ],
        ),
        (
            "mediation_participants",
            &["调解案件", "外部参与人", "参与角色"],
            &["TJ-01", "合成外部参与者", "参与人"],
        ),
        (
            "mediation_actions",
            &["调解案件", "处理日期", "调解或回访类型", "过程记录"],
            &["TJ-01", "2026-02-28", "回访", "合成仅本机回访记录"],
        ),
        (
            "engineering_projects",
            &[
                "项目编号",
                "项目名称",
                "建设地点",
                "建设内容",
                "预算（元）",
                "施工单位",
                "计划完工",
                "工程状态",
            ],
            &[
                "GC-01",
                "合成道路工程",
                "村西",
                "示例道路维护",
                "2345.67",
                "合成施工单位",
                "2026-11-02",
                "在建",
            ],
        ),
        (
            "meeting_records",
            &[
                "会议编号",
                "会议名称",
                "会议类型",
                "会议日期",
                "会议议题",
                "会议内容",
                "会议结论",
                "会议状态",
            ],
            &[
                "HY-01",
                "合成会议",
                "办公会议",
                "2026-02-28",
                "设施维护",
                "合成会议内容",
                "合成会议结论",
                "已召开",
            ],
        ),
        (
            "meeting_participants",
            &["所属会议", "个人档案", "参会角色"],
            &["HY-01", "P3-R01", "主持"],
        ),
        (
            "public_records",
            &[
                "公开编号",
                "公开标题",
                "公开类别",
                "来源会议",
                "公开日期",
                "公开内容",
                "公开状态",
            ],
            &[
                "GK-01",
                "合成公开材料",
                "村务",
                "HY-01",
                "2026-03-01",
                "合成公布文本",
                "已公开",
            ],
        ),
    ];
    let mut keys = BTreeMap::new();
    for (table, headers, row) in cases {
        keys.insert(*table, round_trip(&store, &mut conn, table, headers, row));
    }
    assert_eq!(
        catalog::tables().count() - catalog::TABLES.len(),
        cases.len()
    );
    assert_eq!(
        scalar(&conn, "SELECT area_milli_m2 FROM land_parcels"),
        12345
    );
    assert_eq!(
        scalar(&conn, "SELECT quantity_milli FROM collective_resources"),
        7050
    );
    assert_eq!(
        scalar(&conn, "SELECT budget_cents FROM engineering_projects"),
        234567
    );
    assert_eq!(
        scalar(&conn, "SELECT amount_cents FROM land_contracts"),
        10003
    );
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );

    let task = catalog::find("women_service_records").unwrap();
    let person: String = conn
        .query_row("SELECT id FROM residents", [], |row| row.get(0))
        .unwrap();
    let record = records::save(
        &conn,
        task,
        None,
        &fields(&[
            ("resident_id", &person),
            ("service_type", "咨询"),
            ("service_date", "2026-03-01"),
            ("status", "completed"),
            ("mediation_case_id", &keys["mediation_cases"]),
        ]),
        None,
    )
    .unwrap();
    assert_eq!(
        records::detail(&conn, task, &record).unwrap().values["mediation_case_id"],
        keys["mediation_cases"]
    );

    let meeting = records::print_sheet(&conn, "meeting_records", &keys["meeting_records"]).unwrap();
    assert!(meeting
        .rows
        .contains(&vec!["会议结论".into(), "合成会议结论".into()]));
    assert!(meeting
        .rows
        .contains(&vec!["参会人员".into(), "合成专项居民 · 主持".into()]));
    let public = records::print_sheet(&conn, "public_records", &keys["public_records"]).unwrap();
    assert!(public
        .rows
        .contains(&vec!["来源会议".into(), "合成会议".into()]));
    assert!(public
        .rows
        .contains(&vec!["公开内容".into(), "合成公布文本".into()]));
}

#[test]
fn funds_report_matches_filtered_ledger_and_export_with_negative_net() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let table = catalog::find("collective_fund_records").unwrap();
    let source = csv(
        table.key,
        &[
            "发生日期",
            "收支方向",
            "收支类别",
            "收支摘要",
            "金额（元）",
            "凭证号",
        ],
        &[
            &["2026-02-01", "收入", "维护", "合成收入甲", "100.01", "0001"],
            &["2026-02-02", "支出", "维护", "合成支出甲", "120.03", "0002"],
            &["2026-02-03", "收入", "租金", "另一类别", "700.00", "0003"],
            &["2026-03-01", "收入", "维护", "其他期间", "999.00", "0004"],
        ],
    );
    let preview = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    transfer::commit(
        &store,
        &mut conn,
        &source,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let mut filter = Filter {
        from: "2026-02-01".into(),
        to: "2026-02-28".into(),
        category: "维护".into(),
        ..Filter::default()
    };
    let result = records::list(&conn, table, &filter, 0).unwrap();
    assert_eq!(result.total, 2);
    assert_eq!(
        result.totals,
        vec![
            ("收入合计（元）".into(), "100.01".into()),
            ("支出合计（元）".into(), "120.03".into()),
            ("收支净额（元）".into(), "-20.02".into())
        ]
    );
    let workbook = transfer::export(&conn, table, &filter).unwrap();
    let mut xlsx = Xlsx::new(Cursor::new(STANDARD.decode(&workbook).unwrap())).unwrap();
    let cells = xlsx.worksheet_range("资金收支").unwrap();
    assert_eq!(cells.height(), 3);
    assert_eq!(cells[(1, 4)].to_string(), "120.03");
    assert_eq!(cells[(2, 4)].to_string(), "100.01");
    filter.status = "income".into();
    let result = records::list(&conn, table, &filter, 0).unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.totals[2].1, "100.01");

    let invalid = csv(
        table.key,
        &["发生日期", "收支方向", "收支类别", "收支摘要", "金额（元）"],
        &[
            &["2026-02-11", "收入", "维护", "无金额", "0"],
            &["2026-02-14", "支出", "维护", "多一位小数", "1.111"],
        ],
    );
    let preview = transfer::preview(&store, &mut conn, &invalid, &Job::default()).unwrap();
    assert_eq!(preview.invalid, 2);
    assert!(preview.token.is_none());
}

#[test]
fn contract_links_are_exclusive_and_safe_undo_preserves_later_references() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let asset = catalog::find("collective_assets").unwrap();
    let asset_file = csv(
        asset.key,
        &["资产编号", "资产名称", "资产类型", "资产状态"],
        &[&["A", "合成资产", "设备", "在册"]],
    );
    let preview = transfer::preview(&store, &mut conn, &asset_file, &Job::default()).unwrap();
    let asset_batch = transfer::commit(
        &store,
        &mut conn,
        &asset_file,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let asset_id = records::list(&conn, asset, &Filter::default(), 0)
        .unwrap()
        .rows
        .remove(0)
        .id;
    let resource = round_trip(
        &store,
        &mut conn,
        "collective_resources",
        &["资源编号", "资源名称", "资源类型", "面积（㎡）", "资源状态"],
        &["R", "合成资源", "地域", "5.555", "在册"],
    );
    let contract = round_trip(
        &store,
        &mut conn,
        "collective_contracts",
        &[
            "合同编号",
            "合同名称",
            "合同类型",
            "合同对方",
            "合同开始",
            "合同状态",
        ],
        &["C", "合成协议", "租赁", "测试方", "2026-01-01", "履行中"],
    );
    let links = catalog::find("collective_contract_links").unwrap();
    let source = csv(
        links.key,
        &["三资合同", "关联资产", "关联资源"],
        &[&["C", "A", ""], &["C", "", "R"]],
    );
    let preview = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    assert_eq!(preview.inserted, 2);
    let links_batch = transfer::commit(
        &store,
        &mut conn,
        &source,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_contract_links"),
        2
    );
    let record = records::detail(&conn, asset, &asset_id).unwrap();
    assert!(records::archive(&conn, asset, &asset_id, &record.revision)
        .unwrap_err()
        .contains("引用"));
    assert!(
        snapshots::undo(&mut conn, &store.import_snapshots, &asset_batch)
            .unwrap_err()
            .contains("相关记录")
    );
    let invalid = fields(&[
        ("contract_id", &contract),
        ("asset_id", &asset_id),
        ("resource_id", &resource),
    ]);
    assert!(records::save(&conn, links, None, &invalid, None)
        .unwrap_err()
        .contains("且只能"));
    let again = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    assert_eq!(again.invalid, 2);
    assert!(again.token.is_none());
    snapshots::undo(&mut conn, &store.import_snapshots, &links_batch).unwrap();
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_contract_links"),
        0
    );
    snapshots::undo(&mut conn, &store.import_snapshots, &asset_batch).unwrap();
    assert_eq!(scalar(&conn, "SELECT count(*) FROM collective_assets"), 0);
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_contracts"),
        1
    );
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_resources"),
        1
    );
}

#[test]
fn collective_precision_workflow_and_print_validation_reject_invalid_updates() {
    let (_dir, store, _, _) = fixture();
    let conn = store.connection.lock().unwrap();
    let save = |name, data: &[(&str, &str)]| {
        records::save(
            &conn,
            catalog::find(name).unwrap(),
            None,
            &fields(data),
            None,
        )
    };
    assert!(save(
        "land_parcels",
        &[
            ("parcel_no", "A"),
            ("name", "合成"),
            ("location", "合成位置"),
            ("land_type", "耕地"),
            ("area_milli_m2", "1.0001"),
            ("status", "active")
        ]
    )
    .unwrap_err()
    .contains("3 位"));
    assert!(save(
        "collective_resources",
        &[
            ("resource_no", "R"),
            ("name", "合成"),
            ("resource_type", "材料"),
            ("quantity_milli", "2.005"),
            ("status", "active")
        ]
    )
    .unwrap_err()
    .contains("计量单位"));
    assert!(save(
        "engineering_projects",
        &[
            ("project_no", "G"),
            ("name", "合成"),
            ("location", "合成位置"),
            ("construction_content", "测试"),
            ("planned_start", "2026-03-02"),
            ("planned_end", "2026-03-01"),
            ("status", "active")
        ]
    )
    .is_err());
    assert!(save(
        "public_records",
        &[
            ("public_no", "F"),
            ("title", "合成"),
            ("category", "村务"),
            ("content", "公告"),
            ("status", "published")
        ]
    )
    .unwrap_err()
    .contains("公开日期"));
    assert!(save(
        "mediation_cases",
        &[
            ("case_no", "T"),
            ("case_type", "合成"),
            ("description", "处理描述"),
            ("case_date", "2026-05-01"),
            ("follow_up_date", "2026-02-01"),
            ("status", "active")
        ]
    )
    .unwrap_err()
    .contains("回访日期"));
    let archived = save(
        "public_records",
        &[
            ("public_no", "F"),
            ("title", "合成归档公告"),
            ("category", "村务"),
            ("content", "公告"),
            ("status", "published"),
            ("public_date", "2026-03-01"),
        ],
    )
    .unwrap();
    let table = catalog::find("public_records").unwrap();
    let row = records::detail(&conn, table, &archived).unwrap();
    records::archive(&conn, table, &archived, &row.revision).unwrap();
    let print = records::print_sheet(&conn, "public_records", &archived).unwrap();
    assert!(print
        .rows
        .contains(&vec!["归档状态".into(), "已归档".into()]));
}

#[test]
fn engineering_archive_lookup_preserves_existing_project_details() {
    let (_dir, store, _, _) = fixture();
    let conn = store.connection.lock().unwrap();
    let table = catalog::find("engineering_projects").unwrap();
    let legacy = records::save(
        &conn,
        table,
        None,
        &fields(&[
            ("project_no", "OLD-P1"),
            ("name", "旧档案"),
            ("location", "原地址"),
            ("construction_content", "既有资料"),
            ("status", "active"),
            ("budget_cents", "15950.09"),
        ]),
        None,
    )
    .unwrap();
    let created = records::save(
        &conn,
        table,
        None,
        &fields(&[("name", "排水工程"), ("budget_cents", "15950.08")]),
        None,
    )
    .unwrap();
    for query in ["15950.08", "排水"] {
        let listing = records::list(
            &conn,
            table,
            &Filter {
                query: query.into(),
                ..Default::default()
            },
            0,
        )
        .unwrap();
        assert_eq!(listing.total, 1);
        assert_eq!(listing.rows[0].id, created);
        assert!(listing.groups.is_empty() && listing.totals.is_empty());
    }
    let old = records::detail(&conn, table, &legacy).unwrap();
    records::save(
        &conn,
        table,
        Some((&legacy, &old.revision)),
        &fields(&[("name", "更正旧档案"), ("budget_cents", "15950.10")]),
        None,
    )
    .unwrap();
    let old = records::detail(&conn, table, &legacy).unwrap();
    assert_eq!(old.values["location"], "原地址");
    assert_eq!(old.values["construction_content"], "既有资料");
    assert_eq!(old.values["project_no"], "OLD-P1");
    assert_eq!(old.values["status"], "active");
}

#[test]
fn fund_import_blocks_second_entry_unless_marked_new_and_supports_face_batch() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let headers = [
        "发生日期",
        "收支方向",
        "收支类别",
        "收支摘要",
        "金额（元）",
        "凭证号",
        "分录处理",
        "票面金额（元）",
    ];
    let first = csv(
        "collective_fund_records",
        &headers,
        &[&[
            "2026-05-01",
            "收入",
            "租金",
            "分录甲",
            "100.00",
            "V-10",
            "",
            "300.00",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &first, &Job::default()).unwrap();
    assert_eq!(preview.inserted, 1, "{:?}", preview.rows);
    assert!(preview.token.is_some());
    let batch = transfer::commit(
        &store,
        &mut conn,
        &first,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_fund_records"),
        1
    );
    assert_eq!(
        scalar(&conn, "SELECT face_amount_cents FROM collective_vouchers"),
        30000
    );

    let blocked = csv(
        "collective_fund_records",
        &headers,
        &[&[
            "2026-05-01",
            "收入",
            "租金",
            "分录乙",
            "200.00",
            "V-10",
            "",
            "",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &blocked, &Job::default()).unwrap();
    assert_eq!(preview.invalid, 1);
    assert!(preview.token.is_none());
    assert!(
        preview.rows[0].message.contains("新分录") || preview.rows[0].message.contains("原记录编号"),
        "{}",
        preview.rows[0].message
    );

    // Face correction while the voucher still has a single fund line.
    let face_fix = csv(
        "collective_fund_records",
        &[
            "发生日期",
            "收支方向",
            "收支类别",
            "收支摘要",
            "金额（元）",
            "凭证号",
            "票面金额（元）",
        ],
        &[&[
            "2026-05-01",
            "收入",
            "租金",
            "分录甲",
            "100.00",
            "V-10",
            "400.00",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &face_fix, &Job::default()).unwrap();
    assert!(preview.token.is_some(), "{:?}", preview.rows);
    assert_eq!(preview.updated, 1, "{:?}", preview.rows);
    let face_batch = transfer::commit(
        &store,
        &mut conn,
        &face_fix,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(&conn, "SELECT face_amount_cents FROM collective_vouchers WHERE voucher_no='V-10'"),
        40000
    );
    snapshots::undo(&mut conn, &store.import_snapshots, &face_batch).unwrap();
    assert_eq!(
        scalar(&conn, "SELECT face_amount_cents FROM collective_vouchers WHERE voucher_no='V-10'"),
        30000
    );

    let allowed = csv(
        "collective_fund_records",
        &headers,
        &[&[
            "2026-05-01",
            "收入",
            "租金",
            "分录乙",
            "200.00",
            "V-10",
            "新分录",
            "",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &allowed, &Job::default()).unwrap();
    assert_eq!(preview.inserted, 1, "{:?}", preview.rows);
    transfer::commit(
        &store,
        &mut conn,
        &allowed,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_fund_records"),
        2
    );

    let duplicate = csv(
        "collective_fund_records",
        &headers,
        &[&[
            "2026-05-01",
            "收入",
            "租金",
            "分录乙",
            "200.00",
            "V-10",
            "新分录",
            "",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &duplicate, &Job::default()).unwrap();
    assert_eq!(preview.invalid, 1);
    assert!(preview.rows[0].message.contains("疑似重复"));

    let same_file_dup = csv(
        "collective_fund_records",
        &headers,
        &[
            &[
                "2026-05-02",
                "支出",
                "维护",
                "相同分录",
                "50.00",
                "V-11",
                "新分录",
                "50.00",
            ],
            &[
                "2026-05-02",
                "支出",
                "维护",
                "相同分录",
                "50.00",
                "V-11",
                "新分录",
                "50.00",
            ],
        ],
    );
    let preview = transfer::preview(&store, &mut conn, &same_file_dup, &Job::default()).unwrap();
    assert_eq!(preview.inserted, 1, "{:?}", preview.rows);
    assert_eq!(preview.invalid, 1, "{:?}", preview.rows);
    assert!(preview.token.is_none());

    let id: String = conn
        .query_row(
            "SELECT id FROM collective_fund_records WHERE summary='分录甲'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let corrected = csv(
        "collective_fund_records",
        &["记录编号", "金额（元）"],
        &[&[id.as_str(), "120.00"]],
    );
    let preview = transfer::preview(&store, &mut conn, &corrected, &Job::default()).unwrap();
    assert_eq!(preview.updated, 1);
    transfer::commit(
        &store,
        &mut conn,
        &corrected,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(
            &conn,
            "SELECT amount_cents FROM collective_fund_records WHERE summary='分录甲'"
        ),
        12000
    );
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_fund_records"),
        2
    );

    let conflict = csv(
        "collective_fund_records",
        &headers,
        &[
            &[
                "2026-05-03",
                "收入",
                "租金",
                "冲突甲",
                "10.00",
                "V-12",
                "新分录",
                "10.00",
            ],
            &[
                "2026-05-03",
                "收入",
                "租金",
                "冲突乙",
                "20.00",
                "V-12",
                "新分录",
                "30.00",
            ],
        ],
    );
    let preview = transfer::preview(&store, &mut conn, &conflict, &Job::default()).unwrap();
    assert_eq!(preview.invalid, 2, "{:?}", preview.rows);
    assert!(preview.token.is_none());

    // Undo the original batch that created the voucher header.
    // Later fund edits block full restore of the fund line, so only verify voucher undo path above.
    let _ = batch;
}

#[test]
fn fund_import_rejects_record_id_with_new_entry_marker() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let source = csv(
        "collective_fund_records",
        &[
            "发生日期",
            "收支方向",
            "收支类别",
            "收支摘要",
            "金额（元）",
            "凭证号",
        ],
        &[&["2026-06-01", "支出", "维护", "基线", "80.00", "V-20"]],
    );
    let preview = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    transfer::commit(
        &store,
        &mut conn,
        &source,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    let id: String = conn
        .query_row("SELECT id FROM collective_fund_records", [], |r| r.get(0))
        .unwrap();
    let bad = csv(
        "collective_fund_records",
        &["记录编号", "金额（元）", "分录处理"],
        &[&[id.as_str(), "90.00", "新分录"]],
    );
    let preview = transfer::preview(&store, &mut conn, &bad, &Job::default()).unwrap();
    assert_eq!(preview.invalid, 1);
    assert!(preview.rows[0].message.contains("不能同时使用"));
}

#[test]
fn fund_import_undo_restores_voucher_header() {
    let (_dir, store, _, _) = fixture();
    let mut conn = store.connection.lock().unwrap();
    let source = csv(
        "collective_fund_records",
        &[
            "发生日期",
            "收支方向",
            "收支类别",
            "收支摘要",
            "金额（元）",
            "凭证号",
            "票面金额（元）",
        ],
        &[&[
            "2026-07-01",
            "收入",
            "租金",
            "撤销样例",
            "88.00",
            "V-30",
            "88.00",
        ]],
    );
    let preview = transfer::preview(&store, &mut conn, &source, &Job::default()).unwrap();
    let batch = transfer::commit(
        &store,
        &mut conn,
        &source,
        &preview.token.unwrap(),
        &Job::default(),
    )
    .unwrap();
    assert_eq!(
        scalar(
            &conn,
            "SELECT count(*) FROM collective_vouchers WHERE voucher_no='V-30' AND deleted_at IS NULL"
        ),
        1
    );
    let changes: i64 = conn
        .query_row(
            "SELECT count(*) FROM import_batch_changes WHERE batch_id=?1",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(changes, 2);
    snapshots::undo(&mut conn, &store.import_snapshots, &batch).unwrap();
    assert_eq!(
        scalar(&conn, "SELECT count(*) FROM collective_fund_records"),
        0
    );
    assert_eq!(
        scalar(
            &conn,
            "SELECT count(*) FROM collective_vouchers WHERE voucher_no='V-30' AND deleted_at IS NULL"
        ),
        0
    );
}
