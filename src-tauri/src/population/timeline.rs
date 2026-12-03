use super::{access, sql_error, Result};
use crate::DatabaseState;
use rusqlite::{params, Connection};
use serde::Serialize;

const PAGE: usize = 30;
type Spec = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

// Only fixed schema expressions are used here. No notes, case descriptions or
// identity fields are selected. Values received from the UI are bound separately.
const SOURCES: &[Spec] = &[
    ("civil", "civil_affairs_cases", "", "x.resident_id", "x.household_id", "coalesce(x.recognition_date,x.application_date)", "'民政登记'"),
    ("civil", "civil_affairs_reviews", "JOIN civil_affairs_cases y ON y.id=x.case_id", "y.resident_id", "y.household_id", "x.review_date", "'民政复核'"),
    ("civil", "civil_affairs_support_records", "JOIN civil_affairs_cases y ON y.id=x.case_id", "y.resident_id", "y.household_id", "x.support_date", "'民政帮扶'"),
    ("party", "party_profiles", "", "x.resident_id", "NULL", "NULL", "'党员身份'"),
    ("party", "party_fee_records", "", "x.resident_id", "NULL", "x.payment_date", "printf('%04d-%02d 党费',x.year,x.month)"),
    ("party", "party_activity_members", "JOIN party_activities y ON y.id=x.activity_id", "x.resident_id", "NULL", "y.activity_date", "'参加党建活动'"),
    ("women", "women_org_members", "", "x.resident_id", "NULL", "NULL", "'妇联任职'"),
    ("women", "women_service_records", "", "x.resident_id", "x.household_id", "x.service_date", "'关爱与服务'"),
    ("women", "women_activity_members", "JOIN women_activities y ON y.id=x.activity_id", "x.resident_id", "NULL", "y.activity_date", "'参加妇联活动'"),
    ("voters", "voter_registrations", "", "x.resident_id", "NULL", "x.registration_date", "'选民登记 · ' || (SELECT name FROM election_batches WHERE id=x.batch_id)"),
    ("voters", "voter_review_records", "JOIN voter_registrations y ON y.id=x.registration_id", "y.resident_id", "NULL", "x.review_date", "'资格核实与异议'"),
    ("health", "family_service_records", "", "x.resident_id", "x.household_id", "x.service_date", "'计生服务'"),
    ("health", "health_service_records", "", "x.resident_id", "NULL", "x.service_date", "'卫生服务'"),
    ("fees", "collection_records", "", "x.resident_id", "x.household_id", "x.payment_date", "'收缴 · ' || (SELECT name FROM collection_projects WHERE id=x.project_id)"),
    ("land", "land_contracts", "", "x.resident_id", "x.household_id", "x.start_date", "'土地合同 · ' || x.contract_no"),
    ("land", "homestead_records", "", "x.resident_id", "x.household_id", "x.approval_date", "'宅基地 · ' || x.homestead_no"),
    ("governance", "visit_records", "", "x.resident_id", "x.household_id", "x.visit_date", "'走访登记'"),
    ("governance", "mediation_cases", "", "mp.resident_id", "NULL", "x.case_date", "'调解 · ' || x.case_no"),
    ("governance", "mediation_actions", "JOIN mediation_cases y ON y.id=x.case_id", "mp.resident_id", "NULL", "x.action_date", "'调解处理与回访'"),
    ("meetings", "meeting_participants", "JOIN meeting_records y ON y.id=x.meeting_id", "x.resident_id", "NULL", "y.meeting_date", "'参加会议'"),
    ("office", "generated_documents", "", "x.resident_id", "x.household_id", "date(x.generated_at)", "'归档文书 · ' || x.document_no"),
    ("office", "custom_ledger_records", "", "x.resident_id", "x.household_id", "x.record_date", "'自定义台账 · ' || x.record_no"),
    ("population", "resident_events", "", "x.resident_id", "NULL", "x.event_date", "CASE x.event_type WHEN 'move_in' THEN '迁入' WHEN 'move_out' THEN '迁出' WHEN 'birth' THEN '出生登记' WHEN 'death' THEN '死亡登记' WHEN 'registration' THEN '初次登记' ELSE '档案更正' END"),
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    category: String,
    label: String,
    date: Option<String>,
    scope: String,
    archived: bool,
    href: Option<String>,
    due_cents: Option<i64>,
    paid_cents: Option<i64>,
    attachments: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Timeline {
    rows: Vec<Item>,
    more: bool,
    due_cents: i64,
    paid_cents: i64,
}

fn for_scope(family: bool) -> &'static str {
    if family {
        "households"
    } else {
        "residents"
    }
}

fn timeline(
    conn: &Connection,
    family: bool,
    id: &str,
    category: &str,
    page: u32,
) -> Result<Timeline> {
    let owner = for_scope(family);
    let valid: bool = conn
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {owner} WHERE id=?1 AND deleted_at IS NULL)"),
            [id],
            |r| r.get(0),
        )
        .map_err(sql_error)?;
    if !valid {
        return Err("档案不存在或已归档。".into());
    }
    let mut arms = Vec::new();
    for &(group, table, base_join, person, house, day, title) in SOURCES {
        if !category.is_empty() && category != group {
            continue;
        }
        let (join, person) = if person == "mp.resident_id" {
            let case = if table == "mediation_cases" {
                "x.id"
            } else {
                "y.id"
            };
            (format!("{base_join} JOIN mediation_participants mp ON mp.case_id={case} AND mp.deleted_at IS NULL"),person)
        } else {
            (base_join.to_owned(), person)
        };
        let occurrence = format!("coalesce({day},'')"); // Do not infer a past home from an undated record.
        let scope = if family {
            format!(
                "CASE WHEN {house}=?1 THEN '家庭直接业务' WHEN EXISTS(
                SELECT 1 FROM household_members m WHERE m.household_id=?1 AND m.resident_id={person}
                AND m.deleted_at IS NULL AND m.is_current=1 AND m.start_date<={occurrence}
                ) THEN '当前家庭成员个人业务' ELSE '历史家庭成员个人业务' END"
            )
        } else {
            "'个人业务'".into()
        };
        let condition = if family {
            format!(
                "{house}=?1 OR ({day} IS NOT NULL AND EXISTS(
              SELECT 1 FROM household_members m WHERE m.household_id=?1 AND m.resident_id={person}
              AND m.deleted_at IS NULL AND m.start_date<={occurrence}
              AND (m.end_date IS NULL OR {occurrence}<m.end_date)))"
            )
        } else {
            format!("{person}=?1")
        };
        let archive = if table == "resident_events" {
            "0"
        } else {
            "x.deleted_at IS NOT NULL"
        };
        let cents = if matches!(table, "party_fee_records" | "collection_records") {
            "x.due_cents AS due,x.paid_cents AS paid"
        } else {
            "NULL AS due,NULL AS paid"
        };
        arms.push(format!(
            "SELECT DISTINCT '{group}' AS category,'{table}' AS kind,x.id,substr({title},1,120) AS label,{day} AS day,{scope} AS scope,{archive} AS archived,{cents},
             (SELECT count(*) FROM attachments a WHERE a.owner_type='{table}' AND a.owner_id=x.id AND a.deleted_at IS NULL) AS attachments
             FROM {table} x {join} WHERE {condition}"
        ));
    }
    if arms.is_empty() {
        return Err("未识别的业务筛选。".into());
    }
    let overview = match family {
        true => "household_id",
        false => "resident_id",
    };
    let (due, paid) = conn
        .query_row(
            &format!(
                "SELECT coalesce(sum(due_cents),0),coalesce(sum(paid_cents),0)
      FROM collection_records WHERE {overview}=?1 AND deleted_at IS NULL"
            ),
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(sql_error)?;
    // Multiple participants in the same family can find one meeting or case. Collapse
    // them on the original business primary key, not on the number of participants.
    let sql=format!("SELECT category,kind,id,label,day,min(scope),archived,due,paid,attachments FROM ({}) GROUP BY kind,id ORDER BY day DESC,kind,id LIMIT ?2 OFFSET ?3",arms.join(" UNION ALL "));
    let mut stmt = conn.prepare_cached(&sql).map_err(sql_error)?;
    let records = stmt
        .query_map(
            params![
                id,
                (PAGE + 1) as i64,
                i64::from(page.min(10000)) * PAGE as i64
            ],
            |r| {
                let kind: String = r.get(1)?;
                let key: String = r.get(2)?;
                let href = match kind.as_str() {
                    "resident_events" => None,
                    "generated_documents" => Some(format!("/documents?record={key}")),
                    "custom_ledger_records" => Some(format!("/ledgers?record={key}")),
                    _ => crate::specialty::archive_route(&kind, &key).map(|p| p.1),
                };
                Ok(Item {
                    id: format!("{kind}/{key}"),
                    category: r.get(0)?,
                    label: r.get(3)?,
                    date: r.get(4)?,
                    scope: r.get(5)?,
                    archived: r.get(6)?,
                    href,
                    due_cents: r.get(7)?,
                    paid_cents: r.get(8)?,
                    attachments: r.get(9)?,
                })
            },
        )
        .map_err(sql_error)?;
    let mut rows = records
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(sql_error)?;
    let more = rows.len() > PAGE;
    rows.truncate(PAGE);
    Ok(Timeline {
        rows,
        more,
        due_cents: due,
        paid_cents: paid,
    })
}

#[tauri::command]
pub(crate) fn archive_timeline(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    id: String,
    category: String,
    page: u32,
) -> Result<Timeline> {
    let family = match kind.as_str() {
        "households" => true,
        "residents" => false,
        _ => return Err("档案类型无效。".into()),
    };
    access(&state, |_, conn| {
        timeline(conn, family, &id, &category, page)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run separately for the P11 synthetic performance receipt"]
    fn p11_measure_timelines() {
        let temp = tempfile::tempdir().unwrap();
        let data = crate::storage::LocalStorage::initialize(temp.path()).unwrap();
        let db = data.connection.lock().unwrap();
        let (person, house, member) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        db.execute("INSERT INTO residents(id,archive_no,name) VALUES(?1,'P11-P','合成性能档案')", [&person]).unwrap();
        db.execute("INSERT INTO households(id,household_no,household_name) VALUES(?1,'P11-PH','合成性能户')", [&house]).unwrap();
        db.execute("INSERT INTO household_members(id,household_id,resident_id,relationship,is_head,is_current,start_date) VALUES(?1,?2,?3,'head',1,1,'2026-01-01')", params![member,house,person]).unwrap();
        db.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<10000)
            INSERT INTO visit_records(id,resident_id,visit_date,content,external_visitor)
            SELECT printf('00000000-0000-4000-8000-%012x',i),?1,'2026-02-01','合成性能内容','合成走访者' FROM n", [&person]).unwrap();
        for (kind, key) in [(false, &person),(true, &house)] {
            let start = std::time::Instant::now();
            let first = timeline(&db, kind, key, "", 0).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(first.rows.len(), PAGE);
            assert!(first.more);
            println!("P11 timeline 10000 rows {} first_page_ms={:.2}", if kind { "household" } else { "resident" }, elapsed.as_secs_f64()*1000.0);
        }
    }

    #[test]
    fn p11_timeline_uses_joined_keys_and_half_open_membership_ranges() {
        let temp = tempfile::tempdir().unwrap();
        let data = crate::storage::LocalStorage::initialize(temp.path()).unwrap();
        let db = data.connection.lock().unwrap();
        let uid = || uuid::Uuid::new_v4().to_string();
        let (person, other, house, a, b, c) = (uid(), uid(), uid(), uid(), uid(), uid());
        db.execute("INSERT INTO residents(id,archive_no,name) VALUES(?1,'P11-A','合成同名'),(?2,'P11-B','合成同名')",params![person,other]).unwrap();
        db.execute(
            "INSERT INTO households(id,household_no,household_name) VALUES(?1,'P11-H','合成家庭')",
            [&house],
        )
        .unwrap();
        db.execute("INSERT INTO household_members(id,household_id,resident_id,relationship,is_head,is_current,start_date,end_date)
             VALUES(?1,?2,?3,'head',1,0,'2026-01-01','2026-06-01')",params![uid(),house,person]).unwrap();
        for (k, key, day) in [
            (&a, &person, "2026-05-31"),
            (&b, &person, "2026-06-01"),
            (&c, &other, "2026-02-01"),
        ] {
            db.execute("INSERT INTO visit_records(id,resident_id,visit_date,content,external_visitor) VALUES(?1,?2,?3,'绝不暴露的合成备注','合成走访者')",params![k,key,day]).unwrap();
        }
        let p = timeline(&db, false, &person, "", 0).unwrap();
        assert_eq!(p.rows.len(), 2);
        let h = timeline(&db, true, &house, "", 0).unwrap();
        assert_eq!(h.rows.len(), 1);
        assert!(h.rows[0].id.ends_with(&a));
        assert_eq!(h.rows[0].scope, "历史家庭成员个人业务");
        assert!(!serde_json::to_string(&h).unwrap().contains("绝不暴露"));
    }
}
