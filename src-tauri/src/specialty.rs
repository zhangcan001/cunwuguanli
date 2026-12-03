mod catalog;
mod records;
#[cfg(test)]
mod tests;
pub(crate) mod transfer;
pub(crate) mod voucher;

fn population_trim(s: &str) -> Result<&str> {
    let s = s.trim();
    if s.chars().count() > 100 || s.chars().any(char::is_control) {
        return Err("筛选条件无效。".into());
    }
    Ok(s)
}

use crate::{
    population::{access, Result},
    DatabaseState,
};
use catalog::{display_field, Field, Kind, Table};
pub(crate) use records::VOTER_STATUS;
use records::{Filter, Input, OptionRow, Page, Row};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use serde::Serialize;

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn sql_error(error: rusqlite::Error) -> String {
    if matches!(error, rusqlite::Error::QueryReturnedNoRows) {
        return "找不到该业务记录。".into();
    }
    match error.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => {
            "记录重复、关联无效或日期顺序不符，请核对后重试。".into()
        }
        _ => "本地专项业务操作失败，请重试。".into(),
    }
}

pub(crate) fn table_key(key: &str) -> Option<&'static str> {
    catalog::find(key).ok().map(|t| t.key)
}

pub(crate) fn archive_route(key: &str, record: &str) -> Option<(&'static str, String)> {
    let table = catalog::find(key).ok()?;
    Some((
        table.label,
        format!("/{}?table={key}&record={record}", table.module),
    ))
}

pub(crate) fn import_batch_route(key: &str, batch: &str) -> Option<String> {
    let table = catalog::find(key).ok()?;
    Some(format!("/{}?table={key}&importBatch={batch}", table.module))
}

pub(crate) fn attachment_owner(key: &str) -> Option<&'static str> {
    catalog::find(key)
        .ok()
        .filter(|t| t.attachment)
        .map(|t| t.key)
}

fn audit(
    conn: &Connection,
    table: &Table,
    action: &str,
    key: Option<&str>,
    batch: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO operation_logs(id,module,action,outcome,target_type,target_id,import_batch_id)
        VALUES(?1,?2,?3,'success',?4,?5,?6)",
        params![id(), table.module, action, table.key, key, batch],
    )
    .map_err(sql_error)?;
    Ok(())
}

pub(crate) fn audit_import_undo(conn: &Connection, key: &str, batch: &str) -> Result<()> {
    audit(conn, catalog::find(key)?, "import_undo", None, Some(batch))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FieldView {
    key: &'static str,
    label: &'static str,
    kind: &'static str,
    required: bool,
    fixed: bool,
    choices: catalog::Choices,
    target: Option<&'static str>,
    private: bool,
}

fn field_view(table: &Table, field: &Field) -> FieldView {
    FieldView {
        key: field.key,
        label: field.label,
        kind: field.kind.key(),
        required: field.required,
        fixed: table.fixed_field(field.key),
        choices: field.kind.choices(),
        target: match field.kind {
            Kind::Link(table) => Some(table),
            _ => None,
        },
        private: matches!(field.kind, Kind::Private),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Tab {
    key: &'static str,
    label: &'static str,
    fields: Vec<FieldView>,
    columns: Vec<FieldView>,
    status: Option<FieldView>,
    date: Option<FieldView>,
    category: Option<FieldView>,
    editable: bool,
    print_archived: bool,
    restorable: bool,
    attachment: bool,
    print: Option<&'static str>,
}

#[tauri::command]
pub(crate) fn specialty_tabs(module: String) -> Vec<Tab> {
    catalog::tables()
        .filter(|table| table.module == module)
        .map(|table| Tab {
            key: table.key,
            label: table.label,
            fields: table
                .fields
                .iter()
                .filter(|field| {
                    table.module != "projects" || matches!(field.key, "name" | "budget_cents")
                })
                .map(|field| {
                    let mut view = field_view(table, field);
                    if table.module == "projects" && field.key == "budget_cents" {
                        view.label = "项目金额（元）";
                        view.required = true;
                    }
                    view
                })
                .collect(),
            columns: table
                .columns
                .iter()
                .filter_map(|key| display_field(table, key))
                .map(|field| {
                    let mut view = field_view(table, field);
                    if table.module == "projects" && field.key == "budget_cents" {
                        view.label = "项目金额（元）";
                    }
                    view
                })
                .collect(),
            status: table
                .status
                .and_then(|key| display_field(table, key))
                .map(|field| field_view(table, field)),
            date: table
                .date
                .and_then(|key| display_field(table, key))
                .map(|field| field_view(table, field)),
            category: table
                .category_filter()
                .map(|field| field_view(table, field)),
            editable: !table.is_contract_link(),
            print_archived: matches!(table.key, "meeting_records" | "public_records"),
            restorable: table.restorable(),
            attachment: table.attachment,
            print: match table.key {
                "election_batches" => Some("打印选民名单"),
                "collection_records" => Some("打印收据"),
                "meeting_records" => Some("打印会议记录"),
                "public_records" => Some("打印公开材料"),
                _ => None,
            },
        })
        .collect()
}

#[tauri::command]
pub(crate) fn specialty_list(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    filter: Filter,
    offset: u32,
) -> Result<Page> {
    access(&state, |_, conn| {
        records::list(conn, catalog::find(&table)?, &filter, offset)
    })
}

#[tauri::command]
pub(crate) fn specialty_detail(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    record: String,
) -> Result<Row> {
    access(&state, |_, conn| {
        records::detail(conn, catalog::find(&table)?, &record)
    })
}

#[tauri::command]
pub(crate) fn specialty_options(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    field: String,
    query: String,
) -> Result<Vec<OptionRow>> {
    let table = catalog::find(&table)?;
    let Some(Kind::Link(target)) = table.field(&field).map(|field| field.kind) else {
        return Err("关联字段无效。".into());
    };
    access(&state, |_, conn| {
        records::options(
            conn,
            &catalog::link(target),
            &query,
            table.key == "collection_records" && field == "household_id",
        )
    })
}

#[tauri::command]
pub(crate) fn specialty_save(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    row: Option<(String, String)>,
    values: Input,
) -> Result<String> {
    access(&state, |_, conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let key = records::save(
            &tx,
            catalog::find(&table)?,
            row.as_ref().map(|(id, rev)| (id.as_str(), rev.as_str())),
            &values,
            None,
        )?;
        tx.commit().map_err(sql_error)?;
        Ok(key)
    })
}

#[tauri::command]
pub(crate) fn specialty_restore(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    row: (String, String),
    values: Input,
) -> Result<String> {
    access(&state, |_, conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let key = records::restore(&tx, catalog::find(&table)?, (&row.0, &row.1), &values)?;
        tx.commit().map_err(sql_error)?;
        Ok(key)
    })
}

#[tauri::command]
pub(crate) fn specialty_archive(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    record: String,
    revision: String,
) -> Result<()> {
    access(&state, |_, conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        records::archive(&tx, catalog::find(&table)?, &record, &revision)?;
        tx.commit().map_err(sql_error)
    })
}

#[derive(Serialize)]
pub(crate) struct Category {
    code: String,
    name: String,
    enabled: bool,
}

fn categories(conn: &Connection) -> Result<Vec<Category>> {
    let mut stmt=conn.prepare("SELECT i.code,i.name,i.is_enabled FROM dict_items i JOIN dict_categories c ON c.id=i.category_id
        WHERE c.code='civil_affairs_category' AND c.deleted_at IS NULL AND i.deleted_at IS NULL ORDER BY i.name,i.code").map_err(sql_error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Category {
                code: r.get(0)?,
                name: r.get(1)?,
                enabled: r.get(2)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn edit_category(conn: &Connection, code: &str, name: &str, enabled: bool) -> Result<()> {
    let code = records::trim(code, 40)?;
    let name = records::trim(name, 80)?;
    if code.is_empty()
        || name.is_empty()
        || !code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("请填写类别名称和稳定代码。代码可用字母、数字、下划线和连字符。".into());
    }
    conn.execute("INSERT INTO dict_categories(id,code,name) VALUES(?1,'civil_affairs_category','民政对象类别') ON CONFLICT(code) DO NOTHING",[id()]).map_err(sql_error)?;
    let key:String=conn.query_row("SELECT id FROM dict_categories WHERE code='civil_affairs_category' AND deleted_at IS NULL",[],|row|row.get(0)).map_err(sql_error)?;
    let existing:Option<String>=conn.query_row("SELECT id FROM dict_items WHERE category_id=?1 AND name=?2 AND code<>?3 AND deleted_at IS NULL",
        params![key,name,code],|r|r.get(0)).optional().map_err(sql_error)?;
    if existing.is_some() {
        return Err("此类别名称已被其他代码使用。".into());
    }
    let count:i64=conn.query_row("SELECT count(*) FROM dict_items WHERE category_id=?1 AND code<>?2 AND deleted_at IS NULL",
        params![key,code],|r|r.get(0)).map_err(sql_error)?;
    if count >= 200 {
        return Err("民政对象类别最多保留 200 项。".into());
    }
    conn.execute("INSERT INTO dict_items(id,category_id,code,name,is_enabled) VALUES(?1,?2,?3,?4,?5)
        ON CONFLICT(category_id,code) DO UPDATE SET name=excluded.name,is_enabled=excluded.is_enabled,deleted_at=NULL,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![id(),key,code,name,enabled]).map_err(sql_error)?;
    audit(
        conn,
        catalog::find("civil_affairs_cases")?,
        "configure_category",
        None,
        None,
    )?;
    Ok(())
}

#[tauri::command]
pub(crate) fn specialty_categories(
    state: tauri::State<'_, DatabaseState>,
) -> Result<Vec<Category>> {
    access(&state, |_, conn| categories(conn))
}

#[tauri::command]
pub(crate) fn specialty_category_save(
    state: tauri::State<'_, DatabaseState>,
    code: String,
    name: String,
    enabled: bool,
) -> Result<Vec<Category>> {
    access(&state, |_, conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        edit_category(&tx, &code, &name, enabled)?;
        tx.commit().map_err(sql_error)?;
        categories(conn)
    })
}

#[derive(Serialize)]
pub(crate) struct PrintSheet {
    title: String,
    columns: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}

#[tauri::command]
pub(crate) fn specialty_print_preview(
    state: tauri::State<'_, DatabaseState>,
    table: String,
    record: String,
) -> Result<PrintSheet> {
    access(&state, |_, conn| {
        records::print_sheet(conn, &table, &record)
    })
}
