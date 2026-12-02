use super::*;
use std::io::Write;

fn word(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, xml) in [
        ("[Content_Types].xml", "<Types/>"),
        ("word/document.xml", "<document/>"),
        ("_rels/.rels", "<Relationships/>"),
    ]
    .into_iter()
    .chain(parts.iter().copied())
    {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn rejects_active_word_parts_and_escapes_in_relationships() {
    check_word(&word(&[])).unwrap();
    for (name, xml) in [
        (
            "word/_rels/document.xml.rels",
            r#"<Relationship Target="https://invalid.invalid" TargetMode="External"/>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationship Target="&#x68;ttps://invalid.invalid"/>"#,
        ),
        (
            "word/header1.xml",
            r#"<doc><instrText>DDE AUTO</instrText></doc>"#,
        ),
        ("word/media/unsafe.svg", "<svg/>"),
        ("word/embeddings/object.bin", "test"),
        (
            "word/styles.xml",
            "<!DOCTYPE a SYSTEM 'https://invalid.invalid/test'><a/>",
        ),
    ] {
        assert!(check_word(&word(&[(name, xml)])).is_err(), "{name}");
    }
}

#[test]
fn template_revision_and_partial_archive_failure_keep_database_and_cipher_files_consistent() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::storage::LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let person = id();
    conn.execute(
        "INSERT INTO residents(id,archive_no,name) VALUES(?1,'R004','合成村民')",
        [&person],
    )
    .unwrap();
    let household = id();
    conn.execute(
        "INSERT INTO households(id,household_no,household_name) VALUES(?1,'H004','合成家庭')",
        [&household],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO household_members(id,household_id,resident_id,relationship,start_date,is_head)
        VALUES(?1,?2,?3,'head','2000-01-01',1)",
        params![id(), household, person],
    )
    .unwrap();
    let input = || NewTemplate {
        name: "合成文书".into(),
        category: "合成".into(),
        output_type: "both".into(),
        filename: "synthetic.docx".into(),
        data: encode(&word(&[])),
        variables: vec![
            Variable {
                key: "resident_name".into(),
                label: "姓名".into(),
                source: "resident_name".into(),
                required: true,
            },
            Variable {
                key: "household_head".into(),
                label: "户主".into(),
                source: "household_head".into(),
                required: false,
            },
        ],
    };
    let old = save_template(&store, &mut conn, input()).unwrap();
    let key = save_template(&store, &mut conn, input()).unwrap();
    assert_ne!(old, key);
    let request = || DraftRequest {
        template: key.clone(),
        kind: "residents".into(),
        subject: person.clone(),
        title: "合成结果".into(),
        number: "DOC-001".into(),
    };
    assert_eq!(
        prepare(&store, &conn, request()).unwrap().values["resident_name"],
        "合成村民"
    );
    let mut family_request = request();
    family_request.kind = "households".into();
    family_request.subject = household;
    assert_eq!(
        prepare(&store, &conn, family_request).unwrap().values["household_head"],
        "合成村民"
    );
    let archive_input = || NewDocument {
        input: request(),
        docx: Some(encode(&word(&[]))),
        pdf: Some(encode(b"%PDF-1.4\n%%EOF\n")),
    };
    conn.execute_batch("CREATE TEMP TRIGGER reject_pdf BEFORE INSERT ON generated_document_outputs WHEN NEW.format='pdf'
        BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(archive(&store, &mut conn, archive_input()).is_err());
    let count = |query| conn.query_row(query, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM generated_documents"), 0);
    assert_eq!(count("SELECT count(*) FROM attachments"), 2);
    assert_eq!(
        std::fs::read_dir(dir.path().join("attachments"))
            .unwrap()
            .count(),
        2
    );
    conn.execute_batch("DROP TRIGGER reject_pdf").unwrap();
    archive(&store, &mut conn, archive_input()).unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM generated_document_outputs", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}
