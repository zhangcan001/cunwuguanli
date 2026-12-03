use super::catalog::{self, Kind, Table};
use super::records::{self, Filter, Input};
use super::{audit, id, sql_error, Result};
use crate::{
    population::access,
    security::Secret,
    spreadsheet::{
        jobs::{Job, Progress, SpreadsheetJobs},
        snapshots::{self, Records, References, Snapshot},
        source::{self, Cell, HeaderRange, Headers, Source},
    },
    storage::LocalStorage,
    DatabaseState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, Mac};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet};

async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(action)
        .await
        .map_err(|_| "专项表格处理失败。")?
}

pub(crate) fn workbook(
    title: &str,
    headers: &[&str],
    numeric_columns: &[usize],
    rows: impl IntoIterator<Item = Vec<String>>,
) -> Result<String> {
    let report = || -> std::result::Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use rust_xlsxwriter::{Color, Format, Workbook};
        let mut book = Workbook::new();
        let sheet = book.add_worksheet();
        sheet.set_name(title)?;
        sheet.set_freeze_panes(1, 0)?;
        let header = Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(Color::RGB(0x1D4B89));
        let number_formats =
            ["0", "0.0", "0.00", "0.000"].map(|format| Format::new().set_num_format(format));
        for (index, title) in headers.iter().enumerate() {
            sheet.write_string_with_format(0, index as u16, *title, &header)?;
            sheet.set_column_width(index as u16, if *title == "记录编号" { 38 } else { 20 })?;
        }
        let mut last = 0;
        for (i, row) in rows.into_iter().enumerate() {
            last = i as u32 + 1;
            for (j, text) in row.into_iter().enumerate() {
                if text.is_empty() {
                    continue;
                }
                if numeric_columns.contains(&j) {
                    let digits = text
                        .split_once('.')
                        .map_or(0, |(_, fraction)| fraction.len());
                    let precision = text
                        .trim_start_matches(['-', '0', '.'])
                        .bytes()
                        .filter(u8::is_ascii_digit)
                        .count();
                    if let (Ok(number), Some(format)) =
                        (text.parse::<f64>(), number_formats.get(digits))
                    {
                        // Keep values beyond Excel's 15 significant digits as text to preserve their value.
                        if precision <= 15 && number.is_finite() {
                            sheet.write_number_with_format(last, j as u16, number, format)?;
                            continue;
                        }
                    }
                }
                sheet.write_string(last, j as u16, text)?;
            }
        }
        sheet.autofilter(0, 0, last, (headers.len() - 1) as u16)?;
        book.save_to_buffer()
    };
    Ok(STANDARD.encode(report().map_err(|_| "无法生成专项 XLSX 文件。")?))
}

pub(super) fn export(conn: &Connection, table: &Table, filter: &Filter) -> Result<String> {
    let fields: Vec<_> = table
        .fields
        .iter()
        .filter(|field| !matches!(field.kind, Kind::Private))
        .collect();
    let extra: Vec<_> = table
        .columns
        .iter()
        .filter(|key| table.field(key).is_none())
        .filter_map(|key| catalog::display_field(table, key))
        .collect();
    let columns: Vec<_> = fields.iter().chain(&extra).map(|field| field.key).collect();
    let rows = records::export_rows(conn, table, &filter, &columns, 10000)?;
    let headers: Vec<_> = std::iter::once("记录编号")
        .chain(fields.iter().chain(&extra).map(|field| field.label))
        .collect();
    let numeric: Vec<_> = fields
        .iter()
        .chain(&extra)
        .enumerate()
        .filter_map(|(i, field)| {
            matches!(
                field.kind,
                Kind::Money | Kind::Measure | Kind::Year | Kind::Month
            )
            .then_some(i + 1)
        })
        .collect();
    let data = rows.into_iter().map(|row| {
        let mut cells = vec![row.id];
        for field in fields.iter().chain(&extra) {
            let value = row
                .values
                .get(field.key)
                .map(String::as_str)
                .unwrap_or_default();
            let display = match field.kind {
                Kind::Link(_) => row
                    .labels
                    .get(field.key)
                    .map(String::as_str)
                    .unwrap_or_default(),
                Kind::Choice(choices) => choices
                    .iter()
                    .find(|(code, _)| *code == value)
                    .map_or(value, |(_, name)| *name),
                _ => value,
            };
            cells.push(display.into());
        }
        cells
    });
    workbook(table.label, &headers, &numeric, data)
}

#[tauri::command]
pub(crate) async fn specialty_export(
    app: tauri::AppHandle,
    table: String,
    filter: Filter,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |_, conn| {
            let table = catalog::find(&table)?;
            let file = export(conn, table, &filter)?;
            audit(conn, table, "export_workbook", None, None)?;
            Ok(file)
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn specialty_template(table: String) -> Result<String> {
    let table = catalog::find(&table)?;
    let fields = std::iter::once("记录编号")
        .chain(table.fields.iter().map(|field| field.label))
        .collect::<Vec<_>>();
    workbook(table.label, &fields, &[], std::iter::empty())
}

#[tauri::command]
pub(crate) async fn specialty_import_sheets(name: String, data: String) -> Result<Vec<String>> {
    blocking(move || Source::new(name, data)?.sheets()).await
}

#[derive(Deserialize)]
pub(crate) struct Request {
    pub(super) table: String,
    pub(super) name: String,
    pub(super) data: String,
    pub(super) sheet: String,
    #[serde(alias = "headerRange")]
    pub(super) header_range: Option<HeaderRange>,
    pub(super) mapping: Option<BTreeMap<String, usize>>,
}

pub(super) struct Work {
    table: &'static Table,
    source: Source,
    sheet: String,
    header: HeaderRange,
    headers: Vec<String>,
    columns: BTreeMap<&'static str, usize>,
    rows: Vec<(u32, Vec<Cell>)>,
}

fn field_labels(table: &Table) -> Vec<(&'static str, &'static str)> {
    std::iter::once(("id", "记录编号"))
        .chain(table.fields.iter().map(|field| (field.key, field.label)))
        .collect()
}

fn field_names(labels: &[(&'static str, &'static str)]) -> Vec<(&'static str, Vec<String>)> {
    labels
        .iter()
        .map(|&(key, label)| {
            let names = source::field_names(key, label, &[]);
            // The bare “id” may refer to a person's identifier in older ledgers.
            (
                key,
                if key == "id" {
                    names.into_iter().skip(1).collect()
                } else {
                    names
                },
            )
        })
        .collect()
}

#[tauri::command]
pub(crate) async fn specialty_import_headers(
    table: String,
    name: String,
    data: String,
    sheet: String,
    header_range: Option<HeaderRange>,
) -> Result<Headers> {
    blocking(move || {
        let labels = field_labels(catalog::find(&table)?);
        let fields = field_names(&labels);
        let parsed = Source::new(name, data)?.worksheet(&sheet, &fields, header_range)?;
        Ok(source::headers(parsed, &fields, labels))
    })
    .await
}

impl Work {
    pub(super) fn parse(request: Request) -> Result<Self> {
        let table = catalog::find(&request.table)?;
        let source = Source::new(request.name, request.data)?;
        let labels = field_labels(table);
        let fields = field_names(&labels);
        let parsed = source.worksheet(&request.sheet, &fields, request.header_range)?;
        if parsed.needs_header_confirmation {
            return Err("表头位置不确定，请先手动应用起止行。".into());
        }
        let mapping = request
            .mapping
            .unwrap_or_else(|| source::suggest(&parsed.headers, &fields));
        let mut columns = BTreeMap::new();
        let mut used = BTreeSet::new();
        for (field, column) in mapping {
            let key = labels
                .iter()
                .find(|(key, _)| *key == field)
                .map(|(key, _)| *key)
                .ok_or("字段映射无效。")?;
            if column >= parsed.headers.len() || !used.insert(column) {
                return Err("字段映射无效，每个来源列只能映射一次。".into());
            }
            columns.insert(key, column);
        }
        if columns.keys().all(|key| *key == "id") || parsed.rows.is_empty() {
            return Err("未找到可导入的业务列或数据行，请使用当前栏目的导入模板。".into());
        }
        Ok(Self {
            table,
            source,
            sheet: request.sheet,
            header: parsed.header,
            headers: parsed.headers,
            columns,
            rows: parsed.rows,
        })
    }

    fn values(&self, conn: &Connection, cells: &[Cell]) -> Result<(Option<String>, Input)> {
        let mut values = Input::new();
        let mut record = None;
        for (key, index) in &self.columns {
            let field = self.table.field(key);
            let Some(cell) = cells.get(*index) else {
                continue;
            };
            let printable = field.map_or("记录编号", |field| field.label);
            let Some((value, text)) = cell.plain().map_err(|e| format!("{printable} · {e}"))?
            else {
                continue;
            };
            if *key == "id" {
                if !text || !records::valid_id(value) {
                    return Err("记录编号须取自同一栏目的导出记录。".into());
                }
                record = Some(value.to_owned());
            } else if let Some(field) = field {
                let data=match field.kind {
                    Kind::Link(target) => {
                        if !text { return Err(format!("{printable}须使用文本编号。")); }
                        records::lookup_ref(conn,&catalog::link(target),value)?.ok_or_else(||format!("{printable}的关联编号无效或已归档。"))?
                    }
                    Kind::Category=>{
                        conn.query_row("SELECT d.code FROM dict_items d JOIN dict_categories c ON c.id=d.category_id
                            WHERE c.code='civil_affairs_category' AND c.deleted_at IS NULL AND d.deleted_at IS NULL
                            AND (d.code=?1 OR d.name=?1) ORDER BY d.code<>?1 LIMIT 1",[value],|r|r.get(0))
                            .optional().map_err(sql_error)?.ok_or("请先在民政类别中维护对应代码或名称。")?
                    }
                    Kind::Date => crate::spreadsheet::validation::date(value)?,
                    Kind::Money | Kind::Measure => {
                        if crate::spreadsheet::validation::scientific(value) ||
                            (!text && value.bytes().filter(u8::is_ascii_digit).count() > 15) {
                            return Err(format!("{printable}疑似科学计数法或精度已丢失，请从原始金额以文本重新导入。"));
                        }
                        value.into()
                    }
                    Kind::Year | Kind::Month => value.into(),
                    _ if text=> value.into(),
                    _=> return Err(format!("{printable}须使用文本。")),
                };
                values.insert(field.key.into(), data);
            }
        }
        Ok((record, values))
    }
}

#[tauri::command]
pub(crate) fn specialty_import_templates(
    state: tauri::State<'_, DatabaseState>,
    table: String,
) -> Result<Vec<source::Template>> {
    let table = catalog::find(&table)?;
    access(&state, |_, conn| source::templates(conn, table.key))
}

#[tauri::command]
pub(crate) async fn specialty_save_import_template(
    app: tauri::AppHandle,
    request: Request,
    name: String,
) -> Result<()> {
    use tauri::Manager;
    blocking(move || {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("请输入 1 至 60 字的模板名称。".into());
        }
        let work = Work::parse(request)?;
        let headers = serde_json::to_string(&work.headers).map_err(|_| "无法保存模板。")?;
        let mapping = serde_json::to_string(&work.columns).map_err(|_| "无法保存模板。")?;
        access(&app.state::<DatabaseState>(), |_, conn| {
            let count: i64 = conn.query_row(
                "SELECT count(*) FROM import_field_mappings WHERE module=?1 AND name<>?2 AND deleted_at IS NULL",
                params![work.table.key, name], |row| row.get(0)
            ).map_err(sql_error)?;
            if count >= 50 { return Err("每个栏目最多保留 50 个映射模板。".into()); }
            conn.execute("INSERT INTO import_field_mappings(id,module,name,source_headers_json,mapping_json)
                VALUES(?1,?2,?3,?4,?5) ON CONFLICT(module,name) DO UPDATE SET
                source_headers_json=excluded.source_headers_json,mapping_json=excluded.mapping_json,
                deleted_at=NULL,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![id(), work.table.key, name, headers, mapping]).map_err(sql_error)?;
            Ok(())
        })
    }).await
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Insert,
    Update,
    Unchanged,
    Invalid,
}

#[derive(Serialize)]
pub(crate) struct Line {
    row: u32,
    status: Outcome,
    message: String,
}

struct Plan {
    line: Line,
    values: Input,
    old: Option<(String, String, Snapshot)>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    pub(super) rows: Vec<Line>,
    pub(super) inserted: usize,
    pub(super) updated: usize,
    pub(super) unchanged: usize,
    pub(super) invalid: usize,
    pub(super) token: Option<String>,
}

fn plans(tx: &mut Transaction<'_>, work: &Work, records: &Records, job: &Job) -> Result<Vec<Plan>> {
    let mut plans = Vec::new();
    let mut seen = BTreeSet::new();
    let mut parsed = Vec::new();
    for (index, (row, cells)) in work.rows.iter().enumerate() {
        job.tick("check", index, work.rows.len() * 2)?;
        parsed.push((*row, work.values(tx, cells)));
    }
    let mut check = tx.savepoint().map_err(sql_error)?;
    for (index, (row, input)) in parsed.into_iter().enumerate() {
        job.tick("check", work.rows.len() + index, work.rows.len() * 2)?;
        let apply = || -> Result<Plan> {
            let (record, values) = input?;
            if values.is_empty() {
                return Err("这一行没有可导入的字段。".into());
            }
            let old = record
                .map(|key| -> Result<_> {
                    if !seen.insert(key.clone()) {
                        return Err("同一记录在表中多次出现。".into());
                    }
                    let row = records::detail(&check, work.table, &key)?;
                    let snapshot = records.get(&check, &key)?;
                    Ok((key, row.revision, snapshot))
                })
                .transpose()?;
            // A row savepoint prevents a failed validation or write from affecting later rows.
            let row_check = check.savepoint().map_err(sql_error)?;
            let previous = old
                .as_ref()
                .map(|(key, revision, _)| (key.as_str(), revision.as_str()));
            let saved = records::save(&row_check, work.table, previous, &values, None)?;
            let after = records.get(&row_check, &saved)?;
            if old.is_none()
                && work.table.key == "collective_fund_records"
                && !after.text("voucher_no").is_empty()
            {
                let exists = row_check.query_row(
                    "SELECT EXISTS(SELECT 1 FROM collective_fund_records
                     WHERE id<>?1 AND deleted_at IS NULL AND trim(voucher_no)=?2 AND record_date=?3 AND direction=?4)",
                    params![saved, after.text("voucher_no"), after.text("record_date"), after.text("direction")],
                    |row| row.get::<_, bool>(0),
                ).map_err(sql_error)?;
                if exists {
                    return Err("同日同方向已有此凭证号。更正请使用原记录编号；若为分录，请核对后手工登记。".into());
                }
            }
            let (status, message) = if let Some((_, _, prior)) = &old {
                if prior.unchanged(&after) {
                    (Outcome::Unchanged, "同一记录，内容一致")
                } else {
                    (Outcome::Update, "更新现有记录")
                }
            } else {
                if records.has_equal_business_row(&row_check, &saved, &after)? {
                    return Err("已有内容相同的有效记录，请核对记录编号或移除此行。".into());
                }
                (Outcome::Insert, "新增业务记录")
            };
            row_check.commit().map_err(sql_error)?;
            Ok(Plan {
                line: Line {
                    row,
                    status,
                    message: message.into(),
                },
                values,
                old,
            })
        };
        match apply() {
            Ok(plan) => plans.push(plan),
            Err(message) => plans.push(Plan {
                line: Line {
                    row,
                    status: Outcome::Invalid,
                    message,
                },
                values: Input::new(),
                old: None,
            }),
        }
    }
    check.rollback().map_err(sql_error)?;
    check.commit().map_err(sql_error)?;
    job.tick("check", work.rows.len() * 2, work.rows.len() * 2)?;
    Ok(plans)
}

fn token(key: &Secret, work: &Work, plans: &[Plan]) -> Result<Option<String>> {
    if plans
        .iter()
        .any(|plan| plan.line.status == Outcome::Invalid)
        || plans
            .iter()
            .all(|plan| plan.line.status == Outcome::Unchanged)
    {
        return Ok(None);
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_ref()).expect("fixed HMAC key");
    let prefix = serde_json::to_vec(&(
        "specialty/v2",
        work.table.key,
        &work.source.name,
        work.source.digest(),
        &work.sheet,
        work.header,
        &work.columns,
    ))
    .map_err(|_| "无法生成专项预览。")?;
    mac.update(&prefix);
    for plan in plans {
        mac.update(&[0]);
        let old = plan.old.as_ref().map(|(key, revision, _)| (key, revision));
        let state = zeroize::Zeroizing::new(
            serde_json::to_vec(&(&plan.line, old, &plan.values))
                .map_err(|_| "无法生成专项预览。")?,
        );
        mac.update(&state);
    }
    Ok(Some(STANDARD.encode(mac.finalize().into_bytes())))
}

pub(super) fn preview(
    store: &LocalStorage,
    conn: &mut Connection,
    work: &Work,
    job: &Job,
) -> Result<Preview> {
    let mut tx = conn.transaction().map_err(sql_error)?;
    let saved = Records::new(&tx, work.table.key)?;
    let plans = plans(&mut tx, work, &saved, job)?;
    let token = token(&store.import_preview, work, &plans)?;
    let mut preview = Preview {
        rows: Vec::new(),
        inserted: 0,
        updated: 0,
        unchanged: 0,
        invalid: 0,
        token,
    };
    for plan in plans {
        *match plan.line.status {
            Outcome::Insert => &mut preview.inserted,
            Outcome::Update => &mut preview.updated,
            Outcome::Unchanged => &mut preview.unchanged,
            Outcome::Invalid => &mut preview.invalid,
        } += 1;
        preview.rows.push(plan.line);
    }
    Ok(preview)
}

pub(super) fn commit(
    store: &LocalStorage,
    conn: &mut Connection,
    work: &Work,
    ticket: &str,
    job: &Job,
) -> Result<String> {
    let mut tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let saved = Records::new(&tx, work.table.key)?;
    let plans = plans(&mut tx, work, &saved, job)?;
    if token(&store.import_preview, work, &plans)?.as_deref() != Some(ticket) {
        return Err("预览已失效或存在待处理数据，请重新预览。".into());
    }
    let references = References::new(&tx, work.table.key)?;
    let batch = id();
    tx.execute(
        "INSERT INTO import_batches(id,file_name,module,worksheet,source_sha256,total_rows)
        VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            batch,
            work.source.name,
            work.table.key,
            work.sheet,
            work.source.digest(),
            plans.len() as i64
        ],
    )
    .map_err(sql_error)?;
    let mut inserted = 0i64;
    let mut updated = 0i64;
    let mut changed = Vec::new();
    let count = plans
        .iter()
        .filter(|p| matches!(p.line.status, Outcome::Insert | Outcome::Update))
        .count();
    for (index, plan) in plans
        .iter()
        .filter(|plan| matches!(plan.line.status, Outcome::Insert | Outcome::Update))
        .enumerate()
    {
        job.tick("write", index, count * 2)?;
        let before = plan.old.as_ref();
        let previous = before.map(|(key, revision, _)| (key.as_str(), revision.as_str()));
        let key = records::save(&tx, work.table, previous, &plan.values, Some(&batch))
            .map_err(|error| format!("第 {} 行失败，整批未写入。{error}", plan.line.row))?;
        changed.push((key, before));
    }
    for (index, (key, before)) in changed.into_iter().enumerate() {
        job.tick("write", count + index, count * 2)?;
        let mut after = saved.get(&tx, &key)?;
        after.references = Some(references.digest(&tx, &key)?);
        if before.is_some() {
            updated += 1;
        } else {
            inserted += 1;
        }
        snapshots::write(
            &tx,
            &store.import_snapshots,
            &batch,
            work.table.key,
            index + 1,
            &key,
            before.map(|(_, _, snapshot)| snapshot),
            &after,
        )?;
    }
    tx.execute(
        "UPDATE import_batches SET status='committed',inserted_rows=?2,updated_rows=?3,
        finished_at=max(started_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1",
        params![batch, inserted, updated],
    )
    .map_err(sql_error)?;
    audit(&tx, work.table, "import", None, Some(&batch))?;
    job.tick("write", count * 2, count * 2)?;
    tx.commit().map_err(sql_error)?;
    Ok(batch)
}

#[tauri::command]
pub(crate) async fn specialty_import_preview(
    app: tauri::AppHandle,
    request: Request,
    job_id: String,
    progress: tauri::ipc::Channel<Progress>,
) -> Result<Preview> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let work = Work::parse(request)?;
        access(&app.state::<DatabaseState>(), |store, conn| {
            preview(store, conn, &work, &job)
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn specialty_import_commit(
    app: tauri::AppHandle,
    request: Request,
    token: String,
    job_id: String,
    progress: tauri::ipc::Channel<Progress>,
) -> Result<String> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let work = Work::parse(request)?;
        access(&app.state::<DatabaseState>(), |store, conn| {
            commit(store, conn, &work, &token, &job)
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Batch {
    id: String,
    name: String,
    sheet: String,
    status: String,
    inserted: i64,
    updated: i64,
    finished_at: String,
}

#[tauri::command]
pub(crate) fn specialty_import_batches(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    offset: u32,
) -> Result<Vec<Batch>> {
    let table = catalog::find(&table)?;
    access(&state, |_, conn| {
        let mut stmt=conn.prepare("SELECT id,file_name,coalesce(worksheet,''),status,inserted_rows,updated_rows,finished_at
            FROM import_batches WHERE module=?1 AND status IN ('committed','reverted') ORDER BY rowid DESC LIMIT 25 OFFSET ?2").map_err(sql_error)?;
        let rows = stmt
            .query_map(params![table.key, offset], |r| {
                Ok(Batch {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    sheet: r.get(2)?,
                    status: r.get(3)?,
                    inserted: r.get(4)?,
                    updated: r.get(5)?,
                    finished_at: r.get(6)?,
                })
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
    })
}

#[tauri::command]
pub(crate) fn specialty_import_undo(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    batch: String,
) -> Result<()> {
    let table = catalog::find(&table)?;
    access(&state, |store, conn| {
        let valid = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM import_batches WHERE id=?1 AND module=?2)",
                params![batch, table.key],
                |r| r.get::<_, bool>(0),
            )
            .map_err(sql_error)?;
        if !valid {
            return Err("该专项批次不存在。".into());
        }
        snapshots::undo(conn, &store.import_snapshots, &batch)
    })
}
