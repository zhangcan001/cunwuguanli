use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Layout {
    header: source::HeaderRange,
    mapping: Mapping,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Issue {
    row: u32,
    outcome: String,
    fields: String,
    reason: String,
    resolved: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Review {
    layout: Layout,
    issues: Vec<Issue>,
    can_retry: bool,
}

fn fingerprint(key: &Secret, work: &Work, skipped: &BTreeSet<u32>) -> Result<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_ref()).expect("fixed key");
    mac.update(b"import-reviewed-rows/v1");
    mac.update(
        &serde_json::to_vec(&(
            &work.sheet,
            work.table.header,
            &work.table.headers,
            &work.mapping,
        ))
        .map_err(|_| "无法校验导入结构。")?,
    );
    for (row, cells) in work
        .table
        .rows
        .iter()
        .filter(|(row, _)| !skipped.contains(row))
    {
        mac.update(&[0]);
        let values = cells
            .iter()
            .map(|cell| cell.source_text())
            .collect::<Vec<_>>();
        let bytes = zeroize::Zeroizing::new(
            serde_json::to_vec(&(row, values)).map_err(|_| "无法校验原表。")?,
        );
        mac.update(&bytes);
    }
    Ok(mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect())
}

fn reason(row: &PreviewRow) -> &'static str {
    let detail = &row.detail;
    if row.outcome == Outcome::Duplicate || detail.contains("重复") || detail.contains("冲突") {
        "记录重复或身份冲突，请核对原表及已有档案。"
    } else if detail.contains("身份证") || detail.contains("校验码") || detail.contains("证件")
    {
        "证件号或证件信息未通过校验，请按原始资料核对。"
    } else if detail.contains("日期") {
        "日期无效，或与已有资料不符。"
    } else if detail.contains("精度") || detail.contains("文本") {
        "格式或精度不符，请按文本格式核对原始资料。"
    } else if detail.contains("家庭") || detail.contains("户主") || detail.contains("成员") {
        "家庭关系或身份关联未通过校验，请按整户核对。"
    } else if detail.contains("必填") || detail.contains("不能为空") || detail.contains("缺少")
    {
        "缺少必要字段，请检查原表和字段映射。"
    } else {
        "记录未通过业务校验；精确说明可在重新预览时查看。"
    }
}

pub(super) fn record<'a>(
    conn: &Connection,
    key: &Secret,
    work: &Work,
    batch: &str,
    rows: impl IntoIterator<Item = &'a PreviewRow>,
) -> Result<()> {
    if let Some(parent) = &work.retry_batch {
        let changed = conn.execute(
            "UPDATE import_batch_issues SET resolved_by=?2 WHERE batch_id=?1
             AND (resolved_by IS NULL OR EXISTS(SELECT 1 FROM import_batches b WHERE b.id=resolved_by AND b.status='reverted'))",
            params![parent, batch],
        ).map_err(sql_error)?;
        if changed != work.table.rows.len() {
            return Err("补录范围已变化，请重新打开原批次。".into());
        }
        return Ok(());
    }
    let rows = rows
        .into_iter()
        .filter(|row| matches!(row.outcome, Outcome::Invalid | Outcome::Duplicate))
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Ok(());
    }
    let skipped = rows.iter().map(|row| row.row).collect::<BTreeSet<_>>();
    let layout = serde_json::to_string(&Layout {
        header: work.table.header,
        mapping: work.mapping.clone(),
    })
    .map_err(|_| "无法记录批次结构。")?;
    conn.execute(
        "INSERT INTO import_batch_reviews(batch_id,layout_json,stable_hmac) VALUES(?1,?2,?3)",
        params![batch, layout, fingerprint(key, work, &skipped)?],
    )
    .map_err(sql_error)?;
    let mut insert = conn.prepare(
        "INSERT INTO import_batch_issues(batch_id,source_row,outcome,field_labels,reason) VALUES(?1,?2,?3,?4,?5)",
    ).map_err(sql_error)?;
    for row in rows {
        let labels = work
            .target
            .fields()
            .iter()
            .filter(|field| row.detail.contains(field.label))
            .map(|field| field.label)
            .collect::<Vec<_>>()
            .join("、");
        let outcome = if row.outcome == Outcome::Duplicate {
            "duplicate"
        } else {
            "invalid"
        };
        insert
            .execute(params![batch, row.row, outcome, labels, reason(row)])
            .map_err(sql_error)?;
    }
    Ok(())
}

fn list(conn: &Connection, batch: &str) -> Result<Option<Review>> {
    if Uuid::parse_str(batch).is_err() {
        return Err("批次编号无效。".into());
    }
    let meta = conn.query_row(
        "SELECT r.layout_json,b.status FROM import_batch_reviews r JOIN import_batches b ON b.id=r.batch_id WHERE b.id=?1",
        [batch], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    ).optional().map_err(sql_error)?;
    let Some((layout, status)) = meta else {
        return Ok(None);
    };
    let layout = serde_json::from_str(&layout).map_err(|_| "无法读取批次结构。")?;
    let mut stmt = conn
        .prepare(
            "SELECT i.source_row,i.outcome,i.field_labels,i.reason,coalesce(b.status='committed',0)
         FROM import_batch_issues i LEFT JOIN import_batches b ON b.id=i.resolved_by
         WHERE i.batch_id=?1 ORDER BY i.source_row",
        )
        .map_err(sql_error)?;
    let cursor = stmt
        .query_map([batch], |r| {
            Ok(Issue {
                row: r.get(0)?,
                outcome: r.get(1)?,
                fields: r.get(2)?,
                reason: r.get(3)?,
                resolved: r.get(4)?,
            })
        })
        .map_err(sql_error)?;
    let issues = cursor
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(sql_error)?;
    let can_retry = status == "committed" && issues.iter().any(|issue| !issue.resolved);
    Ok(Some(Review {
        layout,
        issues,
        can_retry,
    }))
}

pub(super) fn select_retry(
    conn: &Connection,
    key: &Secret,
    work: &mut Work,
    batch: String,
) -> Result<()> {
    let review = list(conn, &batch)?
        .filter(|review| review.can_retry)
        .ok_or("这个批次没有可补录的异常。")?;
    let (module, sheet, signature): (String, String, String) = conn
        .query_row(
            "SELECT b.module,coalesce(b.worksheet,''),r.stable_hmac
         FROM import_batches b JOIN import_batch_reviews r ON b.id=r.batch_id WHERE b.id=?1",
            [&batch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(sql_error)?;
    let skipped = review
        .issues
        .iter()
        .map(|issue| issue.row)
        .collect::<BTreeSet<_>>();
    if module != work.target.table()
        || sheet != work.sheet
        || review.layout.header != work.table.header
        || review.layout.mapping != work.mapping
        || fingerprint(key, work, &skipped)? != signature
    {
        return Err(
            "请用原工作表的副本，只修改异常行。不要排序、增删行、调整已通过的数据或更改字段映射。"
                .into(),
        );
    }
    let pending = review
        .issues
        .into_iter()
        .filter(|issue| !issue.resolved)
        .map(|i| i.row)
        .collect::<BTreeSet<_>>();
    work.table.rows.retain(|(line, _)| pending.contains(line));
    if work.table.rows.len() != pending.len() {
        return Err("有待补录的原表行已清空或不在原位置。请在原行号修正数据。".into());
    }
    work.valid_only = false;
    work.retry_batch = Some(batch);
    Ok(())
}

#[tauri::command]
pub(crate) fn spreadsheet_batch_review(
    state: tauri::State<'_, DatabaseState>,
    batch: String,
) -> Result<Option<Review>> {
    access(&state, |_, conn| list(conn, &batch))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_retry_never_replays_accepted_rows_or_stores_source_text() {
        let (_temp, store) = super::super::tests::fixture();
        let mut conn = store.connection.lock().unwrap();
        let original = "编号,姓名,出生日期\nA,合成甲,1990-01-01\nB,合成乙,日期敏感原值";
        let mut work = super::super::tests::csv(Target::Residents, original);
        work.valid_only = true;
        let job = Job::default();
        let plan = preview(&store, &mut conn, &work, &job).unwrap();
        assert_eq!((plan.counts.insert, plan.counts.invalid), (1, 1));
        let batch = commit(&store, &mut conn, &work, &plan.token.unwrap(), &job).unwrap();
        let review = list(&conn, &batch).unwrap().unwrap();
        assert!(review.can_retry);
        assert_eq!(review.issues[0].row, 3);
        assert_eq!(review.issues[0].fields, "出生日期");
        assert!(!serde_json::to_string(&review).unwrap().contains("敏感原值"));
        let mut reordered = super::super::tests::csv(
            Target::Residents,
            "编号,姓名,出生日期\nB,合成乙,1991-02-03\nA,合成甲,1990-01-01",
        );
        assert!(select_retry(&conn, &store.import_preview, &mut reordered, batch.clone()).is_err());
        let fixed = "编号,姓名,出生日期\nA,合成甲,1990-01-01\nB,合成乙,1991-02-03";
        let mut correction = super::super::tests::csv(Target::Residents, fixed);
        select_retry(&conn, &store.import_preview, &mut correction, batch.clone()).unwrap();
        assert_eq!(
            correction
                .table
                .rows
                .iter()
                .map(|row| row.0)
                .collect::<Vec<_>>(),
            [3]
        );
        let plan = preview(&store, &mut conn, &correction, &job).unwrap();
        let resolved = commit(&store, &mut conn, &correction, &plan.token.unwrap(), &job).unwrap();
        assert!(!list(&conn, &batch).unwrap().unwrap().can_retry);
        assert!(snapshots::undo(&mut conn, &store.import_snapshots, &batch).is_err());
        let mut repeated = super::super::tests::csv(Target::Residents, fixed);
        assert!(select_retry(&conn, &store.import_preview, &mut repeated, batch.clone()).is_err());
        snapshots::undo(&mut conn, &store.import_snapshots, &resolved).unwrap();
        assert!(list(&conn, &batch).unwrap().unwrap().can_retry);
    }
}
