use super::*;

#[test]
fn all_report_groups_query_existing_schema_and_exact_funds_match_period() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::storage::LocalStorage::initialize(dir.path()).unwrap();
    let conn = store.connection.lock().unwrap();
    for spec in REPORTS {
        for (group, _) in spec.groups {
            let filter = Filter {
                report: spec.key.into(),
                group: (*group).into(),
                from: "".into(),
                to: "".into(),
            };
            assert_eq!(report_query(&conn, &filter).unwrap().total, 0);
        }
    }
    for (day, direction, amount) in [
        ("2026-05-01", "income", 10001),
        ("2026-05-03", "expense", 12003),
        ("2026-06-01", "income", 40000),
    ] {
        conn.execute("INSERT INTO collective_fund_records(id,record_date,direction,category,amount_cents,summary)
            VALUES(?1,?2,?3,'维护',?4,'合成')",params![id(),day,direction,amount]).unwrap();
    }
    let report = report_query(
        &conn,
        &Filter {
            report: "funds".into(),
            group: "category".into(),
            from: "2026-05-01".into(),
            to: "2026-05-31".into(),
        },
    )
    .unwrap();
    let matches=originals(&conn,&Filter{report:"funds".into(),group:"category".into(),from:"2026-05-01".into(),to:"2026-05-31".into()},"维护",0).unwrap();
    assert_eq!(matches.rows.len(),2);
    assert!(matches.rows.iter().all(|line|line.url.starts_with("/collective?table=collective_fund_records")));
    assert_eq!(report.total, 2);
    assert_eq!(report.rows[0].value.as_deref(), Some("-20.02"));
}
