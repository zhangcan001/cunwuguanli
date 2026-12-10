use super::catalog::{self, Kind, Table};
use super::records::{self, Filter, Input};
use super::{audit, id, sql_error, Result};
use crate::{
    population::{access, identity, residents, PopulationKeys},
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
    let fields = field_labels(table)
        .into_iter()
        .map(|(_, label)| label)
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
    valid_only: bool,
}

fn field_labels(table: &Table) -> Vec<(&'static str, &'static str)> {
    let mut labels: Vec<_> = std::iter::once(("id", "记录编号"))
        .chain(table.fields.iter().map(|field| (field.key, field.label)))
        .collect();
    if matches!(table.key, "party_profiles" | "voter_registrations" | "women_org_members") {
        // Import-only columns: check the resident without retaining extra personal data.
        labels.extend([("resident_identity", "关联居民身份证号码"), ("resident_name_check", "居民姓名（仅核对）")]);
    }
    if table.key == "collective_fund_records" {
        // Import-only: allow an extra voucher entry, or register/correct the face amount.
        labels.extend([("entry_action", "分录处理"), ("face_amount", "票面金额（元）")]);
    }
    labels
}

fn field_names(table: &Table, labels: &[(&'static str, &'static str)]) -> Vec<(&'static str, Vec<String>)> {
    labels
        .iter()
        .map(|&(key, label)| {
            let aliases: &[&str] = match (table.key, key) {
                (_, "resident_identity") => &["身份证", "身份证号", "身份证号码", "公民身份号码", "居民身份证号码"],
                (_, "resident_name_check") => &["姓名", "村民姓名", "选民姓名", "成员姓名"],
                ("collective_fund_records", "entry_action") => &["分录处理", "分录方式"],
                ("collective_fund_records", "face_amount") => &["票面金额", "票面金额（元）", "凭证票面金额"],
                ("party_profiles", "joined_date") => &["入党时间", "入党年月日"],
                ("party_profiles", "confirmed_date") => &["转正时间", "转正年月日"],
                _ => &[],
            };
            let names = source::field_names(key, label, aliases);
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
        let table = catalog::find(&table)?;
        let labels = field_labels(table);
        let fields = field_names(table, &labels);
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
        let fields = field_names(table, &labels);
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
            valid_only: false,
        })
    }

    fn values(&self, conn: &Connection, keys: &PopulationKeys, cells: &[Cell]) -> Result<ParsedRow> {
        let mut values = Input::new();
        let mut record = None;
        let mut resident_by_card = None;
        let mut roster_name = None;
        let mut entry_action = None;
        let mut face_amount = None;
        for (key, index) in &self.columns {
            let field = self.table.field(key);
            let Some(cell) = cells.get(*index) else {
                continue;
            };
            let printable = match *key {
                "resident_identity" => "关联居民身份证号码",
                "resident_name_check" => "居民姓名",
                "entry_action" => "分录处理",
                "face_amount" => "票面金额（元）",
                _ => field.map_or("记录编号", |field| field.label),
            };
            let Some((value, text)) = cell.plain().map_err(|e| format!("{printable} · {e}"))?
            else {
                continue;
            };
            if *key == "resident_identity" {
                if !text {
                    return Err("身份证须使用原始文本；数字单元格可能已丢失精度。".into());
                }
                resident_by_card = Some(resolve_roster_card(conn, keys, value)?);
            } else if *key == "resident_name_check" {
                if !text {
                    return Err("居民姓名须使用文本。".into());
                }
                roster_name = Some(value);
            } else if *key == "entry_action" {
                if !text {
                    return Err("分录处理须使用文本。".into());
                }
                entry_action = Some(value.trim().to_owned());
            } else if *key == "face_amount" {
                if crate::spreadsheet::validation::scientific(value)
                    || (!text && value.bytes().filter(u8::is_ascii_digit).count() > 15)
                {
                    return Err(
                        "票面金额（元）疑似科学计数法或精度已丢失，请从原始金额以文本重新导入。"
                            .into(),
                    );
                }
                face_amount = Some(value.trim().to_owned());
            } else if *key == "id" {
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
        if let Some(resident) = resident_by_card {
            if values.get("resident_id").is_some_and(|assigned| assigned != &resident) {
                return Err("个人档案编号和身份证指向不同村民，请核对后重试。".into());
            }
            values.insert("resident_id".into(), resident);
        }
        if let Some(name) = roster_name {
            let resident = values.get("resident_id").ok_or("不能仅凭姓名关联，请填写个人档案编号或校验通过的身份证。")?;
            let matches: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM residents WHERE id=?1 AND deleted_at IS NULL AND name=?2)",
                params![resident, name], |r| r.get(0)
            ).map_err(sql_error)?;
            if !matches {
                return Err("姓名与关联居民档案不一致，请核对后重试。".into());
            }
        }
        Ok(ParsedRow {
            record,
            values,
            entry_action,
            face_amount,
        })
    }
}

fn resolve_roster_card(conn: &Connection, keys: &PopulationKeys, clear: &str) -> Result<String> {
    let (card, _, _) = identity::id_info(clear)?;
    let fingerprint = residents::fingerprint(keys, "id", &card);
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM residents WHERE id_number_hmac=?1 AND deleted_at IS NULL AND resident_status='active' LIMIT 2"
    ).map_err(sql_error)?;
    let mut rows = stmt.query([fingerprint]).map_err(sql_error)?;
    let resident = rows.next().map_err(sql_error)?
        .ok_or("身份证未关联已有在册村民，请先核对个人档案。")?.get(0).map_err(sql_error)?;
    if rows.next().map_err(sql_error)?.is_some() {
        return Err("身份证对应多条在册档案，请核对后重试。".into());
    }
    Ok(resident)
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Insert,
    Update,
    Unchanged,
    Invalid,
}

#[derive(Serialize, Debug)]
pub(crate) struct Line {
    row: u32,
    status: Outcome,
    pub(super) message: String,
}

struct ParsedRow {
    record: Option<String>,
    values: Input,
    entry_action: Option<String>,
    face_amount: Option<String>,
}

struct VoucherChange {
    id: String,
    voucher_no: String,
    record_date: String,
    direction: String,
    face_cents: i64,
    before: Option<Snapshot>,
}

struct Plan {
    line: Line,
    values: Input,
    old: Option<(String, String, Snapshot)>,
    voucher: Option<VoucherChange>,
    /// Whether the fund/business row itself needs insert or update (not face-only).
    touch_fund: bool,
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

// Candidate keys narrow review. They never authorize a change without an exported record ID.
fn business_key(table: &str, values: &Input) -> Option<(&'static str, Vec<String>, &'static str)> {
    let get = |key: &str| values.get(key).map(|s| s.trim()).filter(|s| !s.is_empty());
    let tuple = |columns: &[&str]| {
        columns
            .iter()
            .map(|column| get(column).map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    };
    match table {
        "party_fee_records" => {
            let mut args = tuple(&["resident_id","year","month"])?;
            args[1] = args[1].parse::<u32>().ok()?.to_string();
            args[2] = args[2].parse::<u32>().ok()?.to_string();
            Some(("SELECT id,deleted_at IS NOT NULL FROM party_fee_records WHERE resident_id=?1 AND year=?2 AND month=?3 LIMIT 3",
                args,"同人同月已有党费记录"))
        }
        "party_profiles" => Some(("SELECT id,deleted_at IS NOT NULL FROM party_profiles WHERE resident_id=?1 LIMIT 3",
            tuple(&["resident_id"])?,"该居民已有党员档案")),
        "women_org_members" => Some(("SELECT id,deleted_at IS NOT NULL FROM women_org_members WHERE resident_id=?1 AND position_code=?2 AND term_start=?3 LIMIT 3",
            tuple(&["resident_id","position_code","term_start"])?,"该成员已有同一职务与任期")),
        "voter_registrations" => Some(("SELECT id,deleted_at IS NOT NULL FROM voter_registrations WHERE batch_id=?1 AND resident_id=?2 LIMIT 3",
            tuple(&["batch_id","resident_id"])?,"同一届次已有该选民登记")),
        "collection_records" => {
            let project = get("project_id")?;
            let subject = get("resident_id").or_else(|| get("household_id"))?;
            if let Some(receipt) = get("receipt_no") {
                Some(("SELECT id,deleted_at IS NOT NULL FROM collection_records WHERE project_id=?1 AND coalesce(resident_id,household_id)=?2 AND trim(receipt_no)=?3 LIMIT 3",
                    [project,subject,receipt].map(str::to_owned).to_vec(),"该项目主体已有同号收据"))
            } else {
                Some(("SELECT id,deleted_at IS NOT NULL FROM collection_records WHERE project_id=?1 AND coalesce(resident_id,household_id)=?2 AND payment_date=?3 AND trim(coalesce(receipt_no,''))='' LIMIT 3",
                    [project,subject,get("payment_date")?].map(str::to_owned).to_vec(),"该项目主体当天已有无收据的缴费记录"))
            }
        }
        "collective_fund_records" => {
            let mut args = tuple(&["voucher_no","record_date","direction"])?;
            args[2] = match args[2].as_str() {
                "收入" => "income".into(),
                "支出" => "expense".into(),
                _ => args[2].clone(),
            };
            Some(("SELECT id,deleted_at IS NOT NULL FROM collective_fund_records WHERE trim(voucher_no)=?1 AND record_date=?2 AND direction=?3 LIMIT 3",
                args,"同日同方向已有此凭证号"))
        }
        _ => None,
    }
}

fn existing_business(
    conn: &Connection,
    table: &str,
    values: &Input,
) -> Result<Option<(String, &'static str)>> {
    let Some((sql, args, reason)) = business_key(table, values) else {
        return Ok(None);
    };
    let mut statement = conn.prepare_cached(sql).map_err(sql_error)?;
    let hits = statement
        .query_map(rusqlite::params_from_iter(args), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
        })
        .map_err(sql_error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(sql_error)?;
    match hits.as_slice() {
        [] => Ok(None),
        [(id, false)] => Ok(Some((id.clone(), reason))),
        [(_, true)] => Err(format!(
            "已归档：{reason}。请通过原业务流程处理，不覆盖历史。"
        )),
        _ => Err(format!(
            "疑似重复：{reason}，存在多条候选，请核对导出的记录编号。"
        )),
    }
}

fn fund_direction(value: &str) -> Option<&'static str> {
    match value.trim() {
        "income" | "收入" => Some("income"),
        "expense" | "支出" => Some("expense"),
        _ => None,
    }
}

fn voucher_key(values: &Input) -> Option<(String, String, &'static str)> {
    let number = values.get("voucher_no").map(|s| s.trim()).filter(|s| !s.is_empty())?;
    let date = values.get("record_date").map(|s| s.trim()).filter(|s| !s.is_empty())?;
    let direction = values.get("direction").and_then(|s| fund_direction(s))?;
    Some((number.to_owned(), date.to_owned(), direction))
}

fn plan_voucher(
    conn: &Connection,
    values: &Input,
    face: &str,
    claimed: &mut BTreeMap<(String, String, String), i64>,
) -> Result<Option<VoucherChange>> {
    let face = face.trim();
    if face.is_empty() {
        return Ok(None);
    }
    let Some((number, date, direction)) = voucher_key(values) else {
        return Err("没有凭证号不能登记票面金额。请填写凭证号、发生日期和收支方向。".into());
    };
    let cents = super::voucher::parse_face(face)?;
    let key = (number.clone(), date.clone(), direction.to_owned());
    if let Some(prior) = claimed.get(&key) {
        if *prior != cents {
            return Err("同一凭证在文件中出现了不同的票面金额。".into());
        }
        return Ok(None);
    }
    claimed.insert(key, cents);
    let existing: Option<(String, i64)> = conn
        .query_row(
            "SELECT id, face_amount_cents FROM collective_vouchers
             WHERE deleted_at IS NULL AND voucher_no=?1 AND record_date=?2 AND direction=?3",
            params![number, date, direction],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    match existing {
        Some((id, prior)) if prior == cents => Ok(None),
        Some((id, _)) => {
            let vouchers = Records::new(conn, "collective_vouchers")?;
            let before = vouchers.get(conn, &id)?;
            Ok(Some(VoucherChange {
                id,
                voucher_no: number,
                record_date: date,
                direction: direction.to_owned(),
                face_cents: cents,
                before: Some(before),
            }))
        }
        None => Ok(Some(VoucherChange {
            id: id(),
            voucher_no: number,
            record_date: date,
            direction: direction.to_owned(),
            face_cents: cents,
            before: None,
        })),
    }
}

fn with_voucher(mut plan: Plan, voucher: Option<VoucherChange>) -> Plan {
    if let Some(change) = voucher {
        let face_note = if change.before.is_some() {
            "更正凭证票面金额"
        } else {
            "登记凭证票面金额"
        };
        match plan.line.status {
            Outcome::Unchanged => {
                plan.line.status = if change.before.is_some() {
                    Outcome::Update
                } else {
                    Outcome::Insert
                };
                plan.line.message = face_note.into();
            }
            Outcome::Insert | Outcome::Update => {
                plan.line.message = format!("{}；{}", plan.line.message, face_note);
            }
            Outcome::Invalid => {}
        }
        plan.voucher = Some(change);
    }
    plan
}

fn plans(tx: &mut Transaction<'_>, work: &Work, records: &Records, keys: &PopulationKeys, job: &Job) -> Result<Vec<Plan>> {
    let mut plans = Vec::new();
    let mut seen = BTreeSet::new();
    let mut claimed_faces = BTreeMap::new();
    let mut parsed = Vec::new();
    for (index, (row, cells)) in work.rows.iter().enumerate() {
        job.tick("check", index, work.rows.len() * 2)?;
        parsed.push((*row, work.values(tx, keys, cells)));
    }
    let mut face_conflicts = BTreeSet::new();
    if work.table.key == "collective_fund_records" {
        let mut seen_faces = BTreeMap::<(String, String, String), i64>::new();
        for (_, input) in &parsed {
            let Ok(row) = input else { continue };
            let Some(face) = row.face_amount.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let Ok(cents) = super::voucher::parse_face(face) else { continue };
            let Some((number, date, direction)) = voucher_key(&row.values) else { continue };
            let key = (number, date, direction.to_owned());
            if let Some(prior) = seen_faces.get(&key) {
                if *prior != cents {
                    face_conflicts.insert(key);
                }
            } else {
                seen_faces.insert(key, cents);
            }
        }
    }
    let mut check = tx.savepoint().map_err(sql_error)?;
    for (index, (row, input)) in parsed.into_iter().enumerate() {
        job.tick("check", work.rows.len() + index, work.rows.len() * 2)?;
        let apply = || -> Result<Plan> {
            let ParsedRow {
                record,
                values,
                entry_action,
                face_amount,
            } = input?;
            if values.is_empty() {
                return Err("这一行没有可导入的字段。".into());
            }
            if let Some(face) = face_amount.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if let Some((number, date, direction)) = voucher_key(&values) {
                    if face_conflicts.contains(&(number, date, direction.to_owned())) {
                        return Err("同一凭证在文件中出现了不同的票面金额。".into());
                    }
                    let _ = face;
                }
            }
            let new_entry = work.table.key == "collective_fund_records"
                && entry_action.as_deref().map(str::trim) == Some("新分录");
            if new_entry && record.is_some() {
                return Err("记录编号与「新分录」不能同时使用：更正请只填记录编号；新增分录请只填「新分录」。".into());
            }
            let implicit = if record.is_none() && !new_entry {
                existing_business(&check, work.table.key, &values)?
            } else {
                None
            };
            let old = record
                .or_else(|| implicit.as_ref().map(|(id, _)| id.clone()))
                .map(|key| -> Result<_> {
                    if implicit.is_none() && !seen.insert(key.clone()) {
                        return Err("疑似重复：同一记录在表中多次出现。".into());
                    }
                    let snapshot = records
                        .get(&check, &key)
                        .map_err(|_| "数据冲突：本栏目没有这个记录编号。")?;
                    if !snapshot.text("deleted_at").is_empty() {
                        return Err("已归档：业务历史记录不能通过批量导入覆盖。".into());
                    }
                    let row = records::detail(&check, work.table, &key)?;
                    Ok((key, row.revision, snapshot))
                })
                .transpose()?;
            // A row savepoint prevents a failed validation or write from affecting later rows.
            let mut row_check = check.savepoint().map_err(sql_error)?;
            let previous = old
                .as_ref()
                .map(|(key, revision, _)| (key.as_str(), revision.as_str()));
            let saved = records::save(&row_check, work.table, previous, &values, None)?;
            let after = records.get(&row_check, &saved)?;
            if let Some((_, reason)) = implicit {
                let prior = &old
                    .as_ref()
                    .expect("implicit matches have a previous record")
                    .2;
                if !prior.unchanged(&after) {
                    return Err(format!(
                        "数据冲突：{reason}，更正请使用本栏导出的原记录编号。"
                    ));
                }
                row_check.rollback().map_err(sql_error)?;
                row_check.commit().map_err(sql_error)?;
                let voucher = face_amount
                    .as_deref()
                    .map(|face| plan_voucher(&check, &values, face, &mut claimed_faces))
                    .transpose()?
                    .flatten();
                return Ok(with_voucher(
                    Plan {
                        line: Line {
                            row,
                            status: Outcome::Unchanged,
                            message: "业务标识及已提供内容相同，不重复写入".into(),
                        },
                        values,
                        old,
                        voucher: None,
                        touch_fund: false,
                    },
                    voucher,
                ));
            }
            if old.is_none()
                && work.table.key == "collective_fund_records"
                && !after.text("voucher_no").is_empty()
                && !new_entry
            {
                let exists = row_check.query_row(
                    "SELECT EXISTS(SELECT 1 FROM collective_fund_records
                     WHERE id<>?1 AND deleted_at IS NULL AND trim(voucher_no)=?2 AND record_date=?3 AND direction=?4)",
                    params![saved, after.text("voucher_no"), after.text("record_date"), after.text("direction")],
                    |row| row.get::<_, bool>(0),
                ).map_err(sql_error)?;
                if exists {
                    return Err("同日同方向已有此凭证号。更正请使用原记录编号；若为分录，请在「分录处理」填写「新分录」。".into());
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
                    return Err(
                        "疑似重复：已有内容相同的有效记录，请核对记录编号或移除此行。".into(),
                    );
                }
                (Outcome::Insert, "新增业务记录")
            };
            row_check.commit().map_err(sql_error)?;
            let voucher = face_amount
                .as_deref()
                .map(|face| plan_voucher(&check, &values, face, &mut claimed_faces))
                .transpose()?
                .flatten();
            Ok(with_voucher(
                Plan {
                    line: Line {
                        row,
                        status,
                        message: message.into(),
                    },
                    values,
                    old,
                    voucher: None,
                    touch_fund: matches!(status, Outcome::Insert | Outcome::Update),
                },
                voucher,
            ))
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
                voucher: None,
                touch_fund: false,
            }),
        }
    }
    check.rollback().map_err(sql_error)?;
    check.commit().map_err(sql_error)?;
    job.tick("check", work.rows.len() * 2, work.rows.len() * 2)?;
    Ok(plans)
}

fn token(key: &Secret, work: &Work, plans: &[Plan]) -> Result<Option<String>> {
    let mixed = plans
        .iter()
        .any(|plan| plan.line.status == Outcome::Invalid);
    let touches_business_keys = matches!(
        work.table.key,
        "party_profiles"
            | "party_fee_records"
            | "women_org_members"
            | "voter_registrations"
            | "collection_records"
            | "collective_fund_records"
    );
    let mut ids = BTreeSet::new();
    let repeated_id = work.columns.get("id").is_some_and(|column| {
        work.rows
            .iter()
            .filter_map(|(_, cells)| cells.get(*column))
            .map(|cell| cell.source_text().trim())
            .filter(|key| !key.is_empty())
            .any(|key| !ids.insert(key))
    });
    let linked = work
        .table
        .fields
        .iter()
        .any(|field| matches!(field.kind, Kind::Link(key) if key == work.table.key));
    let ambiguous = plans.iter().any(|p| {
        p.line.status == Outcome::Invalid
            && ["数据冲突：", "疑似重复：", "已归档："]
                .iter()
                .any(|prefix| p.line.message.starts_with(prefix))
    });
    let no_changes = plans.iter().all(|plan| {
        !plan.touch_fund && plan.voucher.is_none() && plan.line.status == Outcome::Unchanged
    });
    if (mixed && (!work.valid_only || touches_business_keys || repeated_id || linked || ambiguous))
        || no_changes
    {
        return Ok(None);
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_ref()).expect("fixed HMAC key");
    let prefix = serde_json::to_vec(&(
        "specialty/v3",
        work.table.key,
        &work.source.name,
        work.source.digest(),
        &work.sheet,
        work.header,
        work.valid_only,
        &work.columns,
    ))
    .map_err(|_| "无法生成专项预览。")?;
    mac.update(&prefix);
    for plan in plans {
        mac.update(&[0]);
        let old = plan.old.as_ref().map(|(key, revision, _)| (key, revision));
        let voucher = plan.voucher.as_ref().map(|change| {
            (
                &change.id,
                &change.voucher_no,
                &change.record_date,
                &change.direction,
                change.face_cents,
                change.before.is_some(),
            )
        });
        let state = zeroize::Zeroizing::new(
            serde_json::to_vec(&(&plan.line, old, &plan.values, plan.touch_fund, voucher))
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
    let plans = plans(&mut tx, work, &saved, &store.population_keys, job)?;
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
    let plans = plans(&mut tx, work, &saved, &store.population_keys, job)?;
    if token(&store.import_preview, work, &plans)?.as_deref() != Some(ticket) {
        return Err("预览已失效或存在待处理数据，请重新预览。".into());
    }
    let references = References::new(&tx, work.table.key)?;
    let vouchers = Records::new(&tx, "collective_vouchers")?;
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
    let fund_plans: Vec<_> = plans.iter().filter(|plan| plan.touch_fund).collect();
    let voucher_plans: Vec<_> = plans
        .iter()
        .filter_map(|plan| plan.voucher.as_ref())
        .collect();
    let total_writes = fund_plans.len() + voucher_plans.len();
    for (index, plan) in fund_plans.iter().enumerate() {
        job.tick("write", index, total_writes.max(1) * 2)?;
        let before = plan.old.as_ref();
        let previous = before.map(|(key, revision, _)| (key.as_str(), revision.as_str()));
        let key = records::save(&tx, work.table, previous, &plan.values, Some(&batch))
            .map_err(|error| format!("第 {} 行失败，整批未写入。{error}", plan.line.row))?;
        changed.push((key, before));
    }
    let mut sequence = 0usize;
    for (key, before) in changed {
        sequence += 1;
        job.tick("write", total_writes + sequence - 1, total_writes.max(1) * 2)?;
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
            sequence,
            &key,
            before.map(|(_, _, snapshot)| snapshot),
            &after,
        )?;
    }
    for change in voucher_plans {
        if let Some(before) = &change.before {
            tx.execute(
                "UPDATE collective_vouchers SET face_amount_cents=?2,
                 updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
                params![change.id, change.face_cents],
            )
            .map_err(sql_error)?;
            let after = vouchers.get(&tx, &change.id)?;
            sequence += 1;
            snapshots::write(
                &tx,
                &store.import_snapshots,
                &batch,
                "collective_vouchers",
                sequence,
                &change.id,
                Some(before),
                &after,
            )?;
            updated += 1;
        } else {
            tx.execute(
                "INSERT INTO collective_vouchers(id,voucher_no,record_date,direction,face_amount_cents,remarks)
                 VALUES(?1,?2,?3,?4,?5,NULL)",
                params![
                    change.id,
                    change.voucher_no,
                    change.record_date,
                    change.direction,
                    change.face_cents
                ],
            )
            .map_err(sql_error)?;
            let after = vouchers.get(&tx, &change.id)?;
            sequence += 1;
            snapshots::write(
                &tx,
                &store.import_snapshots,
                &batch,
                "collective_vouchers",
                sequence,
                &change.id,
                None,
                &after,
            )?;
            inserted += 1;
        }
    }
    tx.execute(
        "UPDATE import_batches SET status='committed',inserted_rows=?2,updated_rows=?3,invalid_rows=?4,
        finished_at=max(started_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1",
        params![batch, inserted, updated, plans.iter().filter(|p|p.line.status==Outcome::Invalid).count() as i64],
    )
    .map_err(sql_error)?;
    audit(&tx, work.table, "import", None, Some(&batch))?;
    job.tick("write", total_writes.max(1) * 2, total_writes.max(1) * 2)?;
    tx.commit().map_err(sql_error)?;
    Ok(batch)
}

#[tauri::command]
pub(crate) async fn specialty_import_preview(
    app: tauri::AppHandle,
    request: Request,
    valid_only: Option<bool>,
    job_id: String,
    progress: tauri::ipc::Channel<Progress>,
) -> Result<Preview> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let mut work = Work::parse(request)?;
        work.valid_only = valid_only.unwrap_or(false);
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
    valid_only: Option<bool>,
    job_id: String,
    progress: tauri::ipc::Channel<Progress>,
) -> Result<String> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let mut work = Work::parse(request)?;
        work.valid_only = valid_only.unwrap_or(false);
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
    invalid: i64,
}

#[tauri::command]
pub(crate) async fn specialty_export_import_issues(
    app: tauri::AppHandle,
    request: Request,
    include_original: bool,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        let work = Work::parse(request)?;
        access(&app.state::<DatabaseState>(), |store, conn| {
            let checked = preview(store, conn, &work, &Job::default())?;
            let labels = field_labels(work.table)
                .iter()
                .map(|(_, label)| *label)
                .collect::<Vec<_>>();
            crate::spreadsheet::issues::workbook(
                &work.rows,
                &work.headers,
                &labels,
                checked
                    .rows
                    .iter()
                    .filter(|r| r.status == Outcome::Invalid)
                    .map(|r| (r.row, r.message.as_str())),
                include_original,
            )
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn specialty_import_batches(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    offset: u32,
    batch: Option<String>,
) -> Result<Vec<Batch>> {
    let table = catalog::find(&table)?;
    access(&state, |_, conn| {
        let mut stmt=conn.prepare("SELECT id,file_name,coalesce(worksheet,''),status,inserted_rows,updated_rows,finished_at,invalid_rows
            FROM import_batches WHERE module=?1 AND status IN ('committed','reverted')
            AND (?3 IS NULL OR id=?3) ORDER BY rowid DESC LIMIT 25 OFFSET ?2").map_err(sql_error)?;
        let rows = stmt
            .query_map(params![table.key, offset, batch], |r| {
                Ok(Batch {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    sheet: r.get(2)?,
                    status: r.get(3)?,
                    inserted: r.get(4)?,
                    updated: r.get(5)?,
                    finished_at: r.get(6)?,
                    invalid: r.get(7)?,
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
