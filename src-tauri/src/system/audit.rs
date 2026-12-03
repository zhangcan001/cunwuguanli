use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub(crate) struct Filter {
    module: String,
    action: String,
    outcome: String,
    start: String,
    end: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    id: String,
    date: String,
    module: String,
    action: String,
    outcome: String,
    code: Option<String>,
}

fn scan(conn: &Connection, f: &Filter, offset: u32, limit: u32) -> Result<Vec<Entry>> {
    let module = text(&f.module, 80)?;
    let action = text(&f.action, 80)?;
    if !matches!(f.outcome.as_str(), "" | "success" | "failure" | "cancelled") {
        return Err("请选择有效的操作结果。".into());
    }
    for day in [&f.start, &f.end] {
        if !day.is_empty()
            && (day.len() != 10
                || !conn
                    .query_row("SELECT date(?1,'+0 days') IS ?1", [day], |row| {
                        row.get::<_, bool>(0)
                    })
                    .map_err(db)?)
        {
            return Err("请选择有效的起止日期。".into());
        }
    }
    if !f.start.is_empty() && !f.end.is_empty() && f.start > f.end {
        return Err("起始日期不能晚于结束日期。".into());
    }
    let mut statement = conn
        .prepare(
            "SELECT id,operated_at,module,action,outcome,summary_code FROM operation_logs
         WHERE (?1='' OR module=?1) AND (?2='' OR action=?2) AND (?3='' OR outcome=?3)
           AND (?4='' OR operated_at>=strftime('%Y-%m-%dT%H:%M:%fZ',?4,'utc'))
           AND (?5='' OR operated_at<strftime('%Y-%m-%dT%H:%M:%fZ',?5,'+1 day','utc'))
         ORDER BY operated_at DESC,id DESC LIMIT ?6 OFFSET ?7",
        )
        .map_err(db)?;
    let rows = statement
        .query_map(
            params![module, action, f.outcome, f.start, f.end, limit, offset],
            |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    date: r.get(1)?,
                    module: r.get(2)?,
                    action: r.get(3)?,
                    outcome: r.get(4)?,
                    code: r.get(5)?,
                })
            },
        )
        .map_err(db)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db)
}

#[tauri::command]
pub(crate) fn system_history_options(
    state: tauri::State<'_, DatabaseState>,
) -> Result<(Vec<String>, Vec<String>)> {
    access(&state, |_, conn| {
        let mut modules = conn
            .prepare("SELECT DISTINCT module FROM operation_logs ORDER BY module")
            .map_err(db)?;
        let mut actions = conn
            .prepare("SELECT DISTINCT action FROM operation_logs ORDER BY action")
            .map_err(db)?;
        let m = modules
            .query_map([], |r| r.get(0))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        let a = actions
            .query_map([], |r| r.get(0))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        Ok((m, a))
    })
}

#[tauri::command]
pub(crate) fn system_history(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
    page: u32,
) -> Result<Vec<Entry>> {
    access(&state, |_, conn| {
        scan(conn, &filter, page.saturating_mul(25), 26)
    })
}

#[tauri::command]
pub(crate) async fn system_history_export(app: AppHandle, filter: Filter) -> Result<String> {
    use rust_xlsxwriter::Workbook;
    tauri::async_runtime::spawn_blocking(move || {
        access(&app.state::<DatabaseState>(), |_, conn| {
            let mut book = Workbook::new();
            let sheet = book.add_worksheet();
            sheet
                .set_name("操作历史")
                .map_err(|_| QUERY_ERROR.to_string())?;
            for (i, title) in ["时间 UTC", "模块", "操作", "结果", "结果代码"]
                .iter()
                .enumerate()
            {
                sheet
                    .write_string(0, i as u16, *title)
                    .map_err(|_| QUERY_ERROR.to_string())?;
            }
            let mut offset = 0;
            loop {
                let entries = scan(conn, &filter, offset, 500)?;
                if entries.is_empty() {
                    break;
                }
                for entry in entries {
                    offset += 1;
                    for (column, value) in [
                        entry.date,
                        entry.module,
                        entry.action,
                        entry.outcome,
                        entry.code.unwrap_or_default(),
                    ]
                    .iter()
                    .enumerate()
                    {
                        sheet
                            .write_string(offset, column as u16, value)
                            .map_err(|_| "导出超出表格容量，请缩小日期范围。".to_string())?;
                    }
                }
            }
            let output = book.save_to_buffer().map_err(|_| QUERY_ERROR.to_string())?;
            audit(conn, "system", "export_history", "success", None)?;
            Ok(STANDARD.encode(output))
        })
    })
    .await
    .map_err(|_| QUERY_ERROR.to_string())?
}
