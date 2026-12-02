use super::*;

#[test]
fn frozen_versions_validate_types_and_restore_attachment_after_failed_save() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::storage::LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let definition = || TemplateInput {
        code: "fixture".into(),
        name: "合成台账".into(),
        description: "".into(),
        fields: [
            ("doc", "材料", "attachment", vec![]),
            ("exact", "小数", "decimal", vec![]),
            ("money", "金额", "money", vec![]),
            ("valid", "核验", "boolean", vec![]),
            ("choices", "类型", "multi", vec!["甲", "乙"]),
        ]
        .into_iter()
        .map(|(key, label, kind, options)| Field {
            key: key.into(),
            label: label.into(),
            kind: kind.into(),
            required: true,
            options: options.into_iter().map(str::to_owned).collect(),
        })
        .collect(),
    };
    let key = save_template(&mut conn, definition()).unwrap();
    let record = |decimal: &str| RecordInput {
        template: key.clone(),
        record: None,
        number: "0001".into(),
        date: "2026-06-08".into(),
        kind: "".into(),
        subject: "".into(),
        remarks: "".into(),
        values: [
            ("exact", decimal),
            ("money", "-0.01"),
            ("valid", "0"),
            ("choices", r#"["乙","甲"]"#),
        ]
        .into_iter()
        .map(|(a, b)| (a.into(), b.into()))
        .collect(),
        files: [(
            "doc".into(),
            FileInput {
                name: "synthetic.txt".into(),
                data: encode(b"fixture"),
            },
        )]
        .into_iter()
        .collect(),
    };
    assert!(save_record(&store, &mut conn, record("1.1234567")).is_err());
    assert_eq!(
        std::fs::read_dir(dir.path().join("attachments"))
            .unwrap()
            .count(),
        0
    );
    let record_id = save_record(&store, &mut conn, record("12.340001")).unwrap();
    let filter = Filter {
        template: key.clone(),
        query: "".into(),
        from: "".into(),
        to: "".into(),
        archived: false,
        record: None,
    };
    let row = select_records(&conn, &filter, 25, 0).unwrap().remove(0);
    assert_eq!(row.values["exact"], "12.340001");
    assert_eq!(row.values["money"], "-0.01");
    assert_eq!(row.values["valid"], "0");
    assert_eq!(row.values["choices"], r#"["甲","乙"]"#);
    let attach = &row.values["doc"];
    assert_eq!(
        archives::linked_file(&conn, &store.attachments, attach)
            .unwrap()
            .data,
        encode(b"fixture")
    );
    let next = save_template(&mut conn, definition()).unwrap();
    assert_ne!(next, key);
    assert_eq!(template(&conn, &key).unwrap().status, "superseded");
    assert_eq!(
        select_records(&conn, &filter, 25, 0).unwrap()[0].id,
        record_id
    );
    assert!(save_record(&store, &mut conn, record("1.2"))
        .unwrap_err()
        .contains("当前版本"));
}
