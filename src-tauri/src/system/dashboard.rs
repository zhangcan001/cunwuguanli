use super::*;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Totals {
    residents: i64,
    households: i64,
    assets: String,
    contracts: i64,
    net: String,
    projects: i64,
    ages: [i64; 4],
    year: i64,
    trend: Vec<[String; 2]>,
}

fn totals(conn: &Connection) -> Result<Totals> {
    let (residents, households, contracts, year) = conn
        .query_row(
            "SELECT
          (SELECT count(*) FROM residents WHERE deleted_at IS NULL AND resident_status='active'),
          (SELECT count(*) FROM households WHERE deleted_at IS NULL AND household_status='active'),
          (SELECT count(*) FROM land_contracts WHERE deleted_at IS NULL AND status='active'
            AND start_date<=date('now','localtime') AND (end_date IS NULL OR end_date>=date('now','localtime')))+
          (SELECT count(*) FROM collective_contracts WHERE deleted_at IS NULL AND status='active'
            AND start_date<=date('now','localtime') AND (end_date IS NULL OR end_date>=date('now','localtime'))),
          CAST(strftime('%Y','now','localtime') AS INTEGER)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?)),
        )
        .map_err(db)?;
    let projects = conn
        .query_row(
            "SELECT count(*) FROM engineering_projects WHERE deleted_at IS NULL",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map_err(db)?;
    let ages=conn.query_row(
        "WITH active AS (SELECT CASE WHEN birth_date IS NULL OR birth_date>date('now','localtime') THEN NULL
          ELSE CAST(strftime('%Y','now','localtime') AS INTEGER)-CAST(substr(birth_date,1,4) AS INTEGER)
          - (strftime('%m-%d','now','localtime') < substr(birth_date,6)) END AS age
          FROM residents WHERE deleted_at IS NULL AND resident_status='active')
          SELECT count(*) FILTER(WHERE age<18),count(*) FILTER(WHERE age>=18 AND age<60),
                 count(*) FILTER(WHERE age>=60),count(*) FILTER(WHERE age IS NULL) FROM active",
        [],|r|Ok([r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?])
    ).map_err(db)?;
    let mut asset_query = conn
        .prepare("SELECT original_value_cents FROM collective_assets WHERE deleted_at IS NULL")
        .map_err(db)?;
    let mut assets = 0i128;
    let mut rows = asset_query.query([]).map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        assets += row.get::<_, i64>(0).map_err(db)? as i128;
    }
    let mut cash = [[0i128; 2]; 12];
    let mut query=conn.prepare("SELECT CAST(substr(record_date,6,2) AS INTEGER),direction,amount_cents FROM collective_fund_records
      WHERE deleted_at IS NULL AND record_date>=?1 AND record_date<?2").map_err(db)?;
    let mut rows = query
        .query(params![
            format!("{year:04}-01-01"),
            format!("{:04}-01-01", year + 1)
        ])
        .map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        let month = row.get::<_, u16>(0).map_err(db)? as usize;
        let direction = row.get::<_, String>(1).map_err(db)?;
        if let Some(totals) = cash.get_mut(month.wrapping_sub(1)) {
            totals[usize::from(direction != "income")] += row.get::<_, i64>(2).map_err(db)? as i128;
        }
    }
    let net = cash
        .iter()
        .map(|line| line[0] - line[1])
        .sum::<i128>()
        .to_string();
    let trend = cash
        .into_iter()
        .map(|[a, b]| [a.to_string(), b.to_string()])
        .collect();
    Ok(Totals {
        residents,
        households,
        assets: assets.to_string(),
        contracts,
        net,
        projects,
        ages,
        year,
        trend,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notice {
    id: String,
    title: String,
    due: Option<String>,
    kind: String,
    url: Option<String>,
    status: String,
    automatic: bool,
}

fn notices(conn: &Connection, status: &str, page: u32, limit: u32) -> Result<Vec<Notice>> {
    if !matches!(status, "pending" | "done" | "dismissed") {
        return Err("待办状态无效。".into());
    }
    let mut query=conn.prepare(
        "WITH business(id,title,due,kind,entity,status) AS (
           SELECT id,'土地合同 · '||contract_no,end_date,'合同到期','land_contracts','pending' FROM land_contracts
           WHERE status='active' AND deleted_at IS NULL AND end_date BETWEEN date('now','localtime') AND date('now','localtime','+30 days')
           UNION ALL
           SELECT id,'三资合同 · '||name,end_date,'合同到期','collective_contracts','pending' FROM collective_contracts
           WHERE status='active' AND deleted_at IS NULL AND end_date BETWEEN date('now','localtime') AND date('now','localtime','+30 days')
           UNION ALL
           SELECT c.id,'民政复核到期',c.next_review_date,'民政复核','civil_affairs_cases','pending'
           FROM civil_affairs_cases c WHERE c.deleted_at IS NULL AND c.status='active'
             AND c.next_review_date<=date('now','localtime','+7 days') AND NOT EXISTS(
               SELECT 1 FROM civil_affairs_reviews r WHERE r.case_id=c.id AND r.deleted_at IS NULL AND r.review_date>=c.next_review_date)
           UNION ALL
           SELECT p.id,'收缴项目仍有欠缴',NULL,'收缴欠缴','arrears','pending'
           FROM collection_projects p WHERE p.deleted_at IS NULL
             AND EXISTS(SELECT 1 FROM collection_records r WHERE r.project_id=p.id AND r.deleted_at IS NULL AND r.due_cents>r.paid_cents)
           UNION ALL
           SELECT c.id,'调解待回访',c.follow_up_date,'调解回访','mediation_cases','pending'
           FROM mediation_cases c WHERE c.deleted_at IS NULL AND c.status IN ('active','pending')
             AND c.follow_up_date<=date('now','localtime','+7 days') AND NOT EXISTS(
               SELECT 1 FROM mediation_actions a WHERE a.case_id=c.id AND a.deleted_at IS NULL
                 AND a.action_type IN ('回访','follow_up') AND a.action_date>=c.follow_up_date)
           UNION ALL
           SELECT h.id,'卫生服务待随访',h.next_visit_date,'卫生随访','health_service_records','pending'
           FROM health_service_records h WHERE h.deleted_at IS NULL AND h.status<>'closed'
             AND h.next_visit_date<=date('now','localtime','+7 days') AND NOT EXISTS(
               SELECT 1 FROM health_service_records n WHERE n.resident_id=h.resident_id AND n.service_type=h.service_type
               AND n.id<>h.id AND n.deleted_at IS NULL AND n.service_date>=h.next_visit_date)
           UNION ALL
           SELECT id,'公开材料草稿待处理',NULL,'会议公开','public_records','pending'
           FROM public_records WHERE deleted_at IS NULL AND status='draft'
           UNION ALL
           SELECT 'backup:failed','最近一次自动备份失败',NULL,'备份失败','backup','pending'
           WHERE (SELECT status FROM backup_history WHERE mode='automatic'
                ORDER BY started_at DESC,id DESC LIMIT 1)='failed'
           UNION ALL
           SELECT 'backup:stale','超过 7 天没有经过校验的备份',NULL,'备份检查','backup','pending'
           WHERE EXISTS(SELECT 1 FROM operation_logs WHERE action='startup' AND operated_at<=strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days'))
             AND NOT EXISTS(SELECT 1 FROM backup_history WHERE status='verified' AND verified_at>strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days'))
             AND coalesce((SELECT status FROM backup_history WHERE mode='automatic' ORDER BY started_at DESC,id DESC LIMIT 1),'')<>'failed'
           UNION ALL
           SELECT id,'导入批次含未导入记录',substr(finished_at,1,10),'导入核对','import_batch','pending'
           FROM import_batches WHERE status='committed' AND invalid_rows>0
             AND module IN ('residents','households','household_members') AND finished_at>=strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days')
           UNION ALL
           SELECT id,'专项导入批次含未导入记录',substr(finished_at,1,10),'导入核对','import_batch:'||module,'pending'
           FROM import_batches WHERE status='committed' AND invalid_rows>0
             AND module NOT IN ('residents','households','household_members') AND finished_at>=strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days')
         ), combined(id,title,due,kind,entity,status) AS (
           SELECT * FROM business WHERE ?1='pending'
           UNION ALL
           SELECT id,title,due_at,'本地待办',NULL,status FROM reminders WHERE deleted_at IS NULL AND status=?1
         ) SELECT id,title,due,kind,entity,status FROM combined
           ORDER BY due IS NULL,due,id LIMIT ?2 OFFSET ?3"
    ).map_err(db)?;
    let rows = query
        .query_map(params![status, limit, page.saturating_mul(25)], |r| {
            let id: String = r.get(0)?;
            let entity: Option<String> = r.get(4)?;
            let automatic = entity.is_some();
            let url = entity.and_then(|table| match table.as_str() {
                "arrears" => Some(format!("/collections?projectArrears={id}")),
                "backup" => Some("/backup".into()),
                "import_batch" => Some(format!("/spreadsheet?batch={id}")),
                t if t.starts_with("import_batch:") => crate::specialty::import_batch_route(&t[13..], &id),
                _ => crate::specialty::archive_route(&table, &id).map(|p| p.1),
            });
            Ok(Notice {
                id,
                title: r.get(1)?,
                due: r.get(2)?,
                kind: r.get(3)?,
                url,
                status: r.get(5)?,
                automatic,
            })
        })
        .map_err(db)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db)
}

#[cfg(test)]
#[test]
fn p11_reminders_link_to_source_and_do_not_create_manual_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::storage::LocalStorage::initialize(dir.path()).unwrap();
    let db = store.connection.lock().unwrap();
    let key = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO operation_logs(id,module,action,outcome,operated_at)
        VALUES(?1,'system','startup','success',strftime('%Y-%m-%dT%H:%M:%fZ','now','-8 days'))",
        [&key],
    )
    .unwrap();
    let batch = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO import_batches(id,file_name,module,source_sha256,status,total_rows,inserted_rows,invalid_rows,finished_at)
        VALUES(?1,'synthetic.csv','visit_records',?2,'committed',2,1,1,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![batch,"a".repeat(64)],
    ).unwrap();
    let first = notices(&db, "pending", 0, 26).unwrap();
    let expected = format!("/governance?table=visit_records&importBatch={batch}");
    assert_eq!(first.iter().filter(|n| n.id == batch && n.automatic && n.url.as_deref() == Some(expected.as_str())).count(),1);
    assert_eq!(first.iter().filter(|n| n.id == "backup:stale").count(), 1);
    assert!(first
        .iter()
        .any(|n| n.automatic && n.url.as_deref() == Some("/backup")));
    assert!(notices(&db, "done", 0, 26).unwrap().is_empty());
    assert_eq!(
        db.query_row("SELECT count(*) FROM reminders", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Dashboard {
    totals: Totals,
    office: String,
    animation: bool,
    low_performance: bool,
    pinned: Vec<(&'static str, &'static str, &'static str)>,
    notices: Vec<Notice>,
    more: bool,
    cipher_version: String,
    schema_version: i64,
}

#[tauri::command]
pub(crate) async fn system_dashboard(app: AppHandle) -> Result<Dashboard> {
    tauri::async_runtime::spawn_blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            let settings = configuration::settings(conn)?;
            let mut rows = notices(conn, "pending", 0, 6)?;
            let more = rows.len() > 5;
            rows.truncate(5);
            let pinned = settings
                .pinned
                .iter()
                .filter_map(|key| {
                    configuration::SHORTCUTS
                        .iter()
                        .find(|(code, _, _)| code == key)
                        .copied()
                })
                .collect();
            Ok(Dashboard {
                totals: totals(conn)?,
                office: settings.office,
                animation: settings.animation,
                low_performance: settings.low_performance,
                pinned,
                notices: rows,
                more,
                cipher_version: store.cipher_version.clone(),
                schema_version: crate::database::schema_version(conn).map_err(db)?,
            })
        })
    })
    .await
    .map_err(|_| QUERY_ERROR.to_string())?
}

#[tauri::command]
pub(crate) fn system_appearance(
    state: tauri::State<'_, DatabaseState>,
    animation: bool,
    low_performance: bool,
) -> Result<()> {
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(db)?;
        let mut values = configuration::settings(&tx)?;
        values.animation = animation;
        values.low_performance = low_performance;
        configuration::write(&tx, values)?;
        audit(&tx, "system", "configure_view", "success", None)?;
        tx.commit().map_err(db)
    })
}

#[tauri::command]
pub(crate) fn system_reminders(
    state: tauri::State<'_, DatabaseState>,
    status: String,
    page: u32,
) -> Result<Vec<Notice>> {
    access(&state, |_, conn| notices(conn, &status, page, 26))
}

#[tauri::command]
pub(crate) fn system_reminder_add(
    state: tauri::State<'_, DatabaseState>,
    title: String,
    due: String,
) -> Result<()> {
    let title = text(&title, 120)?;
    if title.is_empty() {
        return Err("请填写待办标题。".into());
    }
    access(&state, |_, conn| {
        let due = if due.is_empty() {
            None
        } else {
            if due.len() != 16 || due.as_bytes()[10] != b'T' {
                return Err("请选择有效的本地提醒时间。".into());
            }
            let timestamp: Option<String> = conn
                .query_row(
                    "SELECT CASE WHEN strftime('%Y-%m-%dT%H:%M',?1,'+0 seconds')=?1
                THEN strftime('%Y-%m-%dT%H:%M:%fZ',?1,'utc') END",
                    [&due],
                    |r| r.get(0),
                )
                .map_err(db)?;
            Some(timestamp.ok_or("请选择有效的本地提醒时间。")?)
        };
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "INSERT INTO reminders(id,title,due_at) VALUES(?1,?2,?3)",
            params![id(), title, due],
        )
        .map_err(db)?;
        audit(&tx, "dashboard", "create_reminder", "success", None)?;
        tx.commit().map_err(db)
    })
}

#[tauri::command]
pub(crate) fn system_reminder_finish(
    state: tauri::State<'_, DatabaseState>,
    key: String,
    outcome: String,
) -> Result<()> {
    if !matches!(outcome.as_str(), "done" | "dismissed") {
        return Err("待办结果无效。".into());
    }
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(db)?;
        let changed = tx
            .execute(
                &format!(
                    "UPDATE reminders SET status=?2,
            completed_at=CASE WHEN ?2='done' THEN {NOW} END,updated_at={NOW}
            WHERE id=?1 AND status='pending' AND deleted_at IS NULL"
                ),
                params![key, outcome],
            )
            .map_err(db)?;
        if changed != 1 {
            return Err("待办已变动，请刷新。".into());
        }
        audit(
            &tx,
            "dashboard",
            "close_reminder",
            "success",
            Some(&outcome),
        )?;
        tx.commit().map_err(db)
    })
}

#[derive(Serialize)]
pub(crate) struct Hit {
    title: String,
    context: String,
    url: String,
}

#[tauri::command]
pub(crate) async fn system_search(app: AppHandle, query: String) -> Result<Vec<Hit>> {
    let query = text(&query, 60)?;
    if query.is_empty() {
        return Ok(vec![]);
    }
    tauri::async_runtime::spawn_blocking(move || {
        access(&app.state::<DatabaseState>(), |_, conn| {
            search(conn, &query)
        })
    })
    .await
    .map_err(|_| QUERY_ERROR.to_string())?
}

fn search(conn: &Connection, query: &str) -> Result<Vec<Hit>> {
    let mut statement=conn.prepare("WITH data(entity,id,title,number,context) AS (
            SELECT 'residents',id,name,archive_no,'村民档案' FROM residents WHERE deleted_at IS NULL
            UNION ALL SELECT 'households',id,household_name,household_no,'家庭档案' FROM households WHERE deleted_at IS NULL
            UNION ALL SELECT 'engineering_projects',id,name,project_no,'村级工程项目' FROM engineering_projects WHERE deleted_at IS NULL
            UNION ALL SELECT 'collective_contracts',id,name,contract_no,'三资合同' FROM collective_contracts WHERE deleted_at IS NULL
            UNION ALL SELECT 'land_contracts',id,contract_no,contract_no,'土地合同' FROM land_contracts WHERE deleted_at IS NULL
            UNION ALL SELECT 'documents',id,title,document_no,'历史文书' FROM generated_documents WHERE deleted_at IS NULL
            UNION ALL SELECT 'ledgers',r.id,t.name,record_no,'自定义台账' FROM custom_ledger_records r
              JOIN custom_ledger_templates t ON t.id=r.template_id WHERE r.deleted_at IS NULL
            ) SELECT entity,id,title,number,context FROM data
            WHERE instr(lower(title),lower(?1))>0 OR instr(lower(number),lower(?1))>0
            ORDER BY (number=?1 OR title=?1) DESC,entity,number LIMIT 18").map_err(db)?;
    let mut rows = statement.query([query]).map_err(db)?;
    let mut hits = Vec::new();
    while let Some(row) = rows.next().map_err(db)? {
        let entity: String = row.get(0).map_err(db)?;
        let id: String = row.get(1).map_err(db)?;
        let context: String = row.get(4).map_err(db)?;
        let number: String = row.get(3).map_err(db)?;
        let url = match entity.as_str() {
            "residents" | "households" | "documents" | "ledgers" => {
                Some(format!("/{entity}?record={id}"))
            }
            _ => crate::specialty::archive_route(&entity, &id).map(|p| p.1),
        };
        if let Some(url) = url {
            hits.push(Hit {
                title: row.get(2).map_err(db)?,
                context: format!("{context} · {number}"),
                url,
            });
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monthly_cash_and_age_bands_come_from_live_records() {
        let directory = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(directory.path()).unwrap();
        let conn = store.connection.lock().unwrap();
        let ids = [
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000002",
            "00000000-0000-4000-8000-000000000003",
            "00000000-0000-4000-8000-000000000004",
            "00000000-0000-4000-8000-000000000005",
        ];
        for (i, (years, status)) in [
            (12, "active"),
            (30, "active"),
            (72, "active"),
            (0, "active"),
            (31, "moved_out"),
        ]
        .into_iter()
        .enumerate()
        {
            conn.execute("INSERT INTO residents(id,archive_no,name,birth_date,resident_status)
                VALUES(?1,?2,'synthetic',CASE WHEN ?3=0 THEN NULL ELSE date('now','localtime','-'||?3||' years') END,?4)",
                params![ids[i],format!("R-{i}"),years,status]).unwrap();
        }
        for (i, (direction, cents, offset)) in [
            ("income", 1203, "+0 years"),
            ("expense", 700, "+0 years"),
            ("expense", 900, "-1 year"),
        ]
        .into_iter()
        .enumerate()
        {
            conn.execute("INSERT INTO collective_fund_records(id,record_date,direction,category,amount_cents,summary)
                VALUES(?1,strftime('%Y-01-21','now','localtime',?2),?3,'synthetic',?4,'synthetic')",
                params![ids[i],offset,direction,cents]).unwrap();
        }
        let computed = totals(&conn).unwrap();
        assert_eq!(computed.ages, [1, 1, 1, 1]);
        assert_eq!(computed.residents, 4);
        assert_eq!(computed.trend[0], ["1203".to_string(), "700".to_string()]);
        assert_eq!(computed.net, "503");
        let hits = search(&conn, "R-1").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, format!("/residents?record={}", ids[1]));
    }
}
