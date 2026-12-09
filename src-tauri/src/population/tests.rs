use super::{households, residents};
use crate::storage::LocalStorage;
use serde::de::DeserializeOwned;

fn input<T: DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).unwrap()
}

fn resident(_number: &str, id_number: Option<&str>, status: &str) -> residents::ResidentInput {
    residents::ResidentInput {
        name: "同名合成档案".into(),
        status: status.into(),
        gender: "unknown".into(),
        birth_date: "2000-02-29".into(),
        registered_address: "".into(),
        current_address: "".into(),
        hukou_type: "".into(),
        hukou_status: "".into(),
        residence_status: "".into(),
        education_level: "".into(),
        occupation: "".into(),
        remarks: "".into(),
        id_number: id_number.map(str::to_string),
        phone: Some("000-1234567".into()),
        event_type: None,
        event_date: None,
    }
}

#[test]
fn p11_manual_identity_rejects_bad_card_and_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut db = store.connection.lock().unwrap();
    let keys = &store.population_keys;
    let card = "999999200002290019";
    assert!(residents::save(
        &mut db,
        keys,
        None,
        resident("P11-NEW", Some("99999920000229001X"), "active")
    )
    .is_err());
    let mut mismatch = resident("P11-NEW", Some(card), "active");
    mismatch.gender = "female".into();
    assert!(residents::save(&mut db, keys, None, mismatch).is_err());
    let id = residents::save(
        &mut db,
        keys,
        None,
        resident("P11-EDIT", Some(card), "active"),
    )
    .unwrap();
    let mut edit = resident("P11-EDIT", None, "active");
    edit.birth_date = "2000-02-28".into();
    assert!(residents::save(&mut db, keys, Some(id), edit).is_err());
}

#[test]
fn resident_edits_preserve_secrets_and_log_status_without_duplicating_id() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let keys = &store.population_keys;
    let card = "999999200002290019";
    let id = residents::save(&mut conn, keys, None, resident("R01", Some(card), "active")).unwrap();
    residents::save(&mut conn, keys, None, resident("R02", None, "active")).unwrap();
    assert!(residents::save(&mut conn, keys, None, resident("R03", Some(card), "active")).is_err());
    let mut edit = resident("R01", None, "moved_out");
    edit.phone = None;
    residents::save(&mut conn, keys, Some(id.clone()), edit).unwrap();
    let rows = residents::list(
        &conn,
        keys,
        &card.to_ascii_lowercase(),
        "",
        0,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].id_mask.as_deref(), Some("•••• 0019"));
    assert_eq!(rows[0].phone_mask.as_deref(), Some("•••• 4567"));
    assert!(rows[0].age.unwrap() > 0);
    let below = super::ListOptions {
        age_max: Some(0),
        ..Default::default()
    };
    assert!(residents::list(&conn, keys, "", "", 0, &below)
        .unwrap()
        .is_empty());
    let events: i64 = conn
        .query_row(
            "SELECT count(*) FROM resident_events WHERE resident_id=?1 AND event_type='move_out'",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);
    assert_eq!(
        residents::list(&conn, keys, "同名", "", 0, &Default::default())
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn household_service_rejects_stale_or_invalid_changes_and_retains_all_terms() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStorage::initialize(dir.path()).unwrap();
    let mut conn = store.connection.lock().unwrap();
    let a = residents::save(
        &mut conn,
        &store.population_keys,
        None,
        resident("R01", None, "active"),
    )
    .unwrap();
    let b = residents::save(
        &mut conn,
        &store.population_keys,
        None,
        resident("R02", None, "active"),
    )
    .unwrap();
    let source = households::save(
        &conn,
        None,
        input(r#"{"number":"H01","name":"原家庭","address":"","remarks":""}"#),
    )
    .unwrap();
    let apply = |conn: &mut rusqlite::Connection,
                 kind: &str,
                 rev: Vec<String>,
                 target: Option<&str>,
                 target_rev: Vec<String>,
                 source_people: Vec<(&str, &str)>,
                 target_people: Vec<(&str, &str)>| {
        let map = |members: Vec<(&str, &str)>| {
            members
                .into_iter()
                .map(|(person, role)| {
                    serde_json::json!({
                        "residentId":person,"relationship":role,"head":role=="head"
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut data = serde_json::json!({"kind":kind,"sourceId":source,"targetId":target,"expectedSource":rev,
          "expectedTarget":target_rev,"remarks":"","source":map(source_people),"target":map(target_people)});
        if kind == "split" {
            data["newHousehold"] =
                serde_json::json!({"number":"H02","name":"新家庭","address":"","remarks":""});
        }
        households::change(conn, serde_json::from_value(data).unwrap())
    };
    let revisions = |conn: &rusqlite::Connection, h: &str| {
        let mut stmt = conn
            .prepare("SELECT id FROM household_members WHERE household_id=?1 AND is_current=1")
            .unwrap();
        stmt.query_map([h], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    };
    assert!(apply(
        &mut conn,
        "adjust",
        vec![],
        None,
        vec![],
        vec![(&a, "other")],
        vec![]
    )
    .is_err());
    apply(
        &mut conn,
        "adjust",
        vec![],
        None,
        vec![],
        vec![(&a, "head"), (&b, "child")],
        vec![],
    )
    .unwrap();
    assert!(apply(
        &mut conn,
        "head_change",
        vec![],
        None,
        vec![],
        vec![(&a, "parent"), (&b, "head")],
        vec![]
    )
    .is_err());
    let rev = revisions(&conn, &source);
    apply(
        &mut conn,
        "head_change",
        rev,
        None,
        vec![],
        vec![(&a, "parent"), (&b, "head")],
        vec![],
    )
    .unwrap();
    let rev = revisions(&conn, &source);
    let revisions_before_split = revisions(&conn, &source);
    assert!(apply(
        &mut conn,
        "split",
        revisions_before_split.clone(),
        None,
        vec![],
        vec![(&a, "head")],
        vec![("00000000-0000-4000-8000-000000000001", "head")],
    )
    .is_err());
    assert_eq!(revisions(&conn, &source), revisions_before_split);
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM households WHERE household_no='H02'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    let new = apply(
        &mut conn,
        "split",
        rev,
        None,
        vec![],
        vec![(&a, "head")],
        vec![(&b, "head")],
    )
    .unwrap();
    let rev = revisions(&conn, &source);
    let target_rev = revisions(&conn, &new);
    apply(
        &mut conn,
        "merge",
        rev,
        Some(&new),
        target_rev,
        vec![],
        vec![(&a, "parent"), (&b, "head")],
    )
    .unwrap();
    assert!(revisions(&conn, &source).is_empty());
    assert_eq!(revisions(&conn, &new).len(), 2);
    assert_eq!(
        conn.query_row(
            "SELECT household_status FROM households WHERE id=?1",
            [&source],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "merged"
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM household_events", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM household_members WHERE is_current=0",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        5
    );
}
