use crate::{database, security};
use rusqlite::{params, Connection, ErrorCode};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn person(conn: &Connection, number: &str) -> String {
    let person = id();
    conn.execute(
        "INSERT INTO residents(id,archive_no,name) VALUES(?1,?2,?3)",
        (&person, number, "同名合成档案"),
    )
    .unwrap();
    person
}

fn household(conn: &Connection, number: &str) -> String {
    let household = id();
    conn.execute(
        "INSERT INTO households(id,household_no,household_name) VALUES(?1,?2,?3)",
        (&household, number, "合成家庭"),
    )
    .unwrap();
    household
}

fn membership(
    conn: &Connection,
    house: &str,
    person: &str,
    head: bool,
    start: &str,
    end: Option<&str>,
) -> rusqlite::Result<String> {
    let membership = id();
    conn.execute(
        "INSERT INTO household_members(id, household_id, resident_id, relationship, is_head,
            is_current, start_date, end_date) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            membership,
            house,
            person,
            if head { "head" } else { "member" },
            head,
            end.is_none(),
            start,
            end
        ],
    )?;
    Ok(membership)
}

fn close_membership(conn: &Connection, membership_id: &str, end: &str) {
    conn.execute(
        "UPDATE household_members SET is_current=0,end_date=?1 WHERE id=?2",
        (end, membership_id),
    )
    .unwrap();
}

fn link_event(
    conn: &Connection,
    event_type: &str,
    from: &str,
    to: &str,
    date: &str,
    person: &str,
    old_membership: &str,
    new_membership: &str,
) -> String {
    let event = id();
    conn.execute(
        "INSERT INTO household_events(id,event_type,old_household_id,new_household_id,event_date)
         VALUES(?1,?2,?3,?4,?5)",
        (&event, event_type, from, to, date),
    )
    .unwrap();
    conn.execute(
        "INSERT INTO household_event_members(id,event_id,resident_id,old_membership_id,new_membership_id)
         VALUES(?1,?2,?3,?4,?5)",
        (id(), &event, person, old_membership, new_membership),
    ).unwrap();
    event
}

fn rejected(result: rusqlite::Result<impl Sized>) {
    assert!(
        matches!(result, Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation))
    );
}

#[test]
fn archived_membership_history_survives_split_merge_and_head_change() {
    let temp = tempfile::tempdir().unwrap();
    let key = security::random_secret().unwrap();
    let (mut conn, _) = database::open(&temp.path().join("relations.db"), &key, true).unwrap();
    let a = person(&conn, "R1");
    let b = person(&conn, "R2");
    let c = person(&conn, "R3");
    let h1 = household(&conn, "H1");
    let h2 = household(&conn, "H2");
    let a_old = membership(&conn, &h1, &a, true, "2024-01-01", None).unwrap();
    let b_old = membership(&conn, &h1, &b, false, "2024-01-01", None).unwrap();
    rejected(membership(&conn, &h2, &b, true, "2024-01-02", None));
    rejected(membership(&conn, &h1, &c, true, "2024-01-02", None));
    rejected(membership(&conn, &h1, &c, false, "2025-02-29", None));
    rejected(membership(&conn, &h1, &id(), false, "2024-01-02", None));

    let tx = conn.transaction().unwrap();
    close_membership(&tx, &b_old, "2024-06-01");
    let b_split = membership(&tx, &h2, &b, true, "2024-06-01", None).unwrap();
    link_event(&tx, "split", &h1, &h2, "2024-06-01", &b, &b_old, &b_split);
    tx.commit().unwrap();

    let tx = conn.transaction().unwrap();
    close_membership(&tx, &b_split, "2024-12-01");
    let b_merged = membership(&tx, &h1, &b, false, "2024-12-01", None).unwrap();
    link_event(
        &tx,
        "merge",
        &h2,
        &h1,
        "2024-12-01",
        &b,
        &b_split,
        &b_merged,
    );
    tx.commit().unwrap();
    rejected(membership(
        &conn,
        &h2,
        &b,
        false,
        "2024-05-01",
        Some("2024-07-01"),
    ));

    let tx = conn.transaction().unwrap();
    close_membership(&tx, &a_old, "2025-01-01");
    close_membership(&tx, &b_merged, "2025-01-01");
    let a_new = membership(&tx, &h1, &a, false, "2025-01-01", None).unwrap();
    let b_new = membership(&tx, &h1, &b, true, "2025-01-01", None).unwrap();
    let change = link_event(
        &tx,
        "head_change",
        &h1,
        &h1,
        "2025-01-01",
        &b,
        &b_merged,
        &b_new,
    );
    rejected(tx.execute(
        "INSERT INTO household_event_members(id,event_id,resident_id,old_membership_id)
         VALUES(?1,?2,?3,?4)",
        (id(), &change, &a, &b_old),
    ));
    tx.execute(
        "INSERT INTO household_event_members(id,event_id,resident_id,old_membership_id,new_membership_id)
         VALUES(?1,?2,?3,?4,?5)", (id(), &change, &a, &a_old, &a_new),
    ).unwrap();
    tx.commit().unwrap();

    assert_eq!(
        conn.query_row(
            "SELECT resident_id FROM household_members WHERE household_id=?1
                        AND is_current=1 AND is_head=1",
            [&h1],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        b
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM household_members", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        6
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM household_events", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM household_event_members", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        4
    );
    rejected(conn.execute("DELETE FROM households WHERE id=?1", [&h2]));
    assert!(conn
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query([])
        .unwrap()
        .next()
        .unwrap()
        .is_none());
    println!(
        "6 membership terms; 3 events; 4 member links; temporal and current overlaps rejected"
    );
}

#[test]
fn business_constraints_enforce_subjects_precision_and_references() {
    let temp = tempfile::tempdir().unwrap();
    let (conn, _) = database::open(
        &temp.path().join("business.db"),
        &security::random_secret().unwrap(),
        true,
    )
    .unwrap();
    let a = person(&conn, "A");
    let b = person(&conn, "B");
    let h = household(&conn, "H");
    let fingerprint = "ab".repeat(32);
    let sealed_placeholder = [0_u8; 28];
    conn.execute(
        "UPDATE residents SET id_number_hmac=?1,id_number_enc=?2,phone_hmac=?1,phone_enc=?2 WHERE id=?3",
        (&fingerprint, &sealed_placeholder, &a),
    ).unwrap();
    rejected(conn.execute(
        "UPDATE residents SET id_number_hmac=?1,id_number_enc=?2 WHERE id=?3",
        (&fingerprint, &sealed_placeholder, &b),
    ));
    conn.execute(
        "UPDATE residents SET phone_hmac=?1,phone_enc=?2 WHERE id=?3",
        (&fingerprint, &sealed_placeholder, &b),
    )
    .unwrap();

    let project = id();
    conn.execute(
        "INSERT INTO collection_projects(id,name,year,subject_type,standard_cents,status)
                  VALUES(?1,'合成项目',2026,'resident',135,'open')",
        [&project],
    )
    .unwrap();
    let collect = |person: Option<&str>, house: Option<&str>, kind: &str| {
        conn.execute(
            "INSERT INTO collection_records(id,project_id,subject_type,resident_id,household_id,
            due_cents,paid_cents,payment_date) VALUES(?1,?2,?3,?4,?5,135,80,'2026-01-02')",
            params![id(), project, kind, person, house],
        )
    };
    collect(Some(&a), None, "resident").unwrap();
    rejected(collect(Some(&a), None, "resident"));
    rejected(collect(Some(&b), Some(&h), "resident"));
    rejected(collect(None, Some(&h), "household"));
    rejected(collect(None, None, "resident"));
    assert_eq!(
        conn.query_row(
            "SELECT unpaid_cents,payment_status FROM collection_balances",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        )
        .unwrap(),
        (55, "partial".into())
    );
    rejected(conn.execute("UPDATE collection_records SET due_cents=135.2", []));

    let batch = id();
    conn.execute(
        "INSERT INTO election_batches(id,batch_no,name,election_type,status)
                  VALUES(?1,'E01','合成选举','local','active')",
        [&batch],
    )
    .unwrap();
    let register = || {
        conn.execute(
            "INSERT INTO voter_registrations(id,batch_id,resident_id,
        qualification_status,registration_status) VALUES(?1,?2,?3,'eligible','registered')",
            (id(), &batch, &a),
        )
    };
    register().unwrap();
    rejected(register());

    let attachment = id();
    let add_attachment = |table: &str, owner: &str| {
        conn.execute(
        "INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,byte_size,
         encrypted_byte_size,sha256,encrypted_sha256) VALUES(?1,?2,?3,'fixture.pdf',?4,2,36,?5,?6)",
        params![attachment, table, owner, format!("{attachment}.vma"), [0_u8; 32], [1_u8; 32]],
    )
    };
    rejected(add_attachment("residents", &id()));
    rejected(add_attachment("not_a_table", &a));
    add_attachment("residents", &b).unwrap();
    rejected(conn.execute("DELETE FROM residents WHERE id=?1", [&b]));
    assert!(conn
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query([])
        .unwrap()
        .next()
        .unwrap()
        .is_none());
    println!("ID fingerprint uniqueness; shared phone; collection XOR, unique and integer precision; voter unique; attachment references");
}

#[test]
fn custom_ledger_values_are_bound_to_field_type_and_template_version() {
    let temp = tempfile::tempdir().unwrap();
    let (conn, _) = database::open(
        &temp.path().join("ledger.db"),
        &security::random_secret().unwrap(),
        true,
    )
    .unwrap();
    let first = id();
    let second = id();
    let field = id();
    let record = id();
    for (revision, template) in [(1, &first), (2, &second)] {
        conn.execute(
            "INSERT INTO custom_ledger_templates(id,code,name,revision,status)
                      VALUES(?1,'fixture','合成台账',?2,'active')",
            (template, revision),
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO custom_ledger_fields(id,template_id,field_key,label,field_type)
                  VALUES(?1,?2,'approved','状态','boolean')",
        (&field, &first),
    )
    .unwrap();
    conn.execute(
        "INSERT INTO custom_ledger_records(id,template_id,record_no)
                  VALUES(?1,?2,'L001')",
        (&record, &first),
    )
    .unwrap();
    let add_value = |template: &str, kind: &str, value: i64| {
        conn.execute(
        "INSERT INTO custom_ledger_values(id,record_id,field_id,template_id,field_type,integer_value)
         VALUES(?1,?2,?3,?4,?5,?6)", (id(), &record, &field, template, kind, value))
    };
    rejected(add_value(&second, "boolean", 1));
    rejected(add_value(&first, "integer", 1));
    rejected(add_value(&first, "boolean", 2));
    add_value(&first, "boolean", 1).unwrap();
    rejected(add_value(&first, "boolean", 1));
    println!("ledger template/version, value shape, Boolean and uniqueness verified");
}
