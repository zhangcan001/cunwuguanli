#[cfg(test)]
mod tests;

use super::*;
use rusqlite::TransactionBehavior;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

type Values = BTreeMap<String, String>;

const TYPES: &[&str] = &[
    "text",
    "long_text",
    "integer",
    "decimal",
    "money",
    "date",
    "single",
    "multi",
    "boolean",
    "attachment",
];

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Field {
    pub key: String,
    pub label: String,
    pub kind: String,
    pub required: bool,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct TemplateInput {
    code: String,
    name: String,
    description: String,
    fields: Vec<Field>,
}

#[derive(Serialize)]
pub(crate) struct Template {
    id: String,
    code: String,
    name: String,
    description: String,
    revision: i64,
    status: String,
    fields: Vec<Field>,
}

fn fields(conn: &Connection, template: &str) -> Result<Vec<(String, Field)>> {
    let mut stmt=conn.prepare("SELECT id,field_key,label,field_type,is_required,options_json FROM custom_ledger_fields
        WHERE template_id=?1 AND deleted_at IS NULL ORDER BY sort_order,id").map_err(error)?;
    let records = stmt
        .query_map([template], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Field {
                    key: r.get(1)?,
                    label: r.get(2)?,
                    kind: r.get(3)?,
                    required: r.get(4)?,
                    options: Vec::new(),
                },
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(error)?;
    records
        .map(|r| {
            let (id, mut field, options) = r.map_err(error)?;
            if let Some(options) = options {
                field.options = serde_json::from_str(&options).map_err(|_| "台账选项结构无效。")?;
            }
            Ok((id, field))
        })
        .collect()
}

fn template(conn: &Connection, key: &str) -> Result<Template> {
    uuid(key)?;
    let mut row = conn
        .query_row(
            "SELECT id,code,name,COALESCE(description,''),revision,status
        FROM custom_ledger_templates WHERE id=?1 AND deleted_at IS NULL",
            [key],
            |r| {
                Ok(Template {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    revision: r.get(4)?,
                    status: r.get(5)?,
                    fields: Vec::new(),
                })
            },
        )
        .map_err(error)?;
    row.fields = fields(conn, key)?
        .into_iter()
        .map(|(_, data)| data)
        .collect();
    Ok(row)
}

fn save_template(conn: &mut Connection, input: TemplateInput) -> Result<String> {
    let code = super::code(&input.code)?;
    let name = bounded(&input.name, 110, true)?;
    let description = bounded(&input.description, 300, false)?;
    if input.fields.is_empty() || input.fields.len() > 40 {
        return Err("每个台账版本需配置 1 至 40 个字段。".into());
    }
    let mut seen = BTreeSet::new();
    let mut names = BTreeSet::new();
    for field in &input.fields {
        let key = super::code(&field.key)?;
        if !seen.insert(key)
            || !names.insert(bounded(&field.label, 70, true)?)
            || !TYPES.contains(&field.kind.as_str())
        {
            return Err("字段代码或名称重复，或字段类型无效。".into());
        }
        let choice = matches!(field.kind.as_str(), "single" | "multi");
        let mut options = BTreeSet::new();
        if choice == field.options.is_empty()
            || field.options.len() > 50
            || field.options.iter().any(|option| {
                bounded(option, 60, true)
                    .map_or(true, |value| value != option || !options.insert(value))
            })
        {
            return Err("单选和多选须配置 1 至 50 个互不重复的选项。".into());
        }
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let version: i64 = tx
        .query_row(
            "SELECT COALESCE(max(revision),0)+1 FROM custom_ledger_templates WHERE code=?1",
            [code],
            |r| r.get(0),
        )
        .map_err(error)?;
    let key = id();
    tx.execute(
        &format!(
            "UPDATE custom_ledger_templates SET status='superseded',updated_at={REVISION}
        WHERE code=?1 AND status='active'"
        ),
        [code],
    )
    .map_err(error)?;
    tx.execute(
        "INSERT INTO custom_ledger_templates(id,code,name,description,status,revision)
        VALUES(?1,?2,?3,NULLIF(?4,''),'active',?5)",
        params![key, code, name, description, version],
    )
    .map_err(error)?;
    for (index, field) in input.fields.into_iter().enumerate() {
        let options = (!field.options.is_empty())
            .then(|| serde_json::to_string(&field.options))
            .transpose()
            .map_err(|_| "无法保存台账选项。")?;
        tx.execute("INSERT INTO custom_ledger_fields(id,template_id,field_key,label,field_type,is_required,sort_order,options_json)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![id(),key,field.key.trim(),field.label.trim(),field.kind,field.required,index as i64,options]).map_err(error)?;
    }
    audit(
        &tx,
        "ledger",
        "save_template",
        "custom_ledger_templates",
        Some(&key),
    )?;
    tx.commit().map_err(error)?;
    Ok(key)
}

#[tauri::command]
pub(crate) fn office_ledger_template_save(
    state: tauri::State<'_, DatabaseState>,
    input: TemplateInput,
) -> Result<String> {
    access(&state, |_, conn| save_template(conn, input))
}

#[tauri::command]
pub(crate) fn office_ledger_templates(
    state: tauri::State<'_, DatabaseState>,
    offset: u32,
    record: Option<String>,
) -> Result<Vec<Template>> {
    access(&state, |_, conn| {
        let mut stmt = conn
            .prepare(
                "SELECT t.id FROM custom_ledger_templates t WHERE t.deleted_at IS NULL
            AND (?2 IS NULL OR t.id=(SELECT template_id FROM custom_ledger_records WHERE id=?2))
            ORDER BY t.code,t.revision DESC LIMIT 25 OFFSET ?1",
            )
            .map_err(error)?;
        let keys = stmt
            .query_map(params![offset, record], |r| r.get::<_, String>(0))
            .map_err(error)?;
        keys.map(|r| template(conn, &r.map_err(error)?)).collect()
    })
}

fn scaled(value: &str, places: usize) -> Result<i128> {
    let (sign, value) = value
        .strip_prefix('-')
        .map_or((1, value), |value| (-1, value));
    let (whole, decimal) = value.split_once('.').unwrap_or((value, ""));
    let bad = "请填写有效数字，并核对小数位数。";
    if whole.is_empty()
        || whole.len() > 16
        || decimal.len() > places
        || !whole
            .bytes()
            .chain(decimal.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(bad.into());
    }
    let base = 10_i128.pow(places as u32);
    let whole = whole.parse::<i128>().map_err(|_| bad)?;
    let frac = decimal.parse::<i128>().unwrap_or(0) * 10_i128.pow((places - decimal.len()) as u32);
    Ok(sign * (whole * base + frac))
}

#[derive(Default)]
struct Entry {
    text: Option<String>,
    integer: Option<i64>,
    date: Option<String>,
    multi: Option<String>,
    attachment: Option<String>,
}

fn typed(conn: &Connection, field: &Field, input: &str) -> Result<Option<Entry>> {
    let mut entry = Entry::default();
    let input = bounded(
        input,
        if field.kind == "long_text" {
            3000
        } else if field.kind == "multi" {
            6500
        } else {
            240
        },
        false,
    )?;
    if input.is_empty() || (field.kind == "multi" && input == "[]") {
        return Ok(None);
    }
    match field.kind.as_str() {
        "text" | "long_text" => entry.text = Some(input.into()),
        "single" if field.options.iter().any(|value| value == input) => {
            entry.text = Some(input.into())
        }
        "multi" => {
            let selected: Vec<String> = serde_json::from_str(input).map_err(|_| "多选值无效。")?;
            if selected.is_empty() {
                return Ok(None);
            }
            let chosen: BTreeSet<_> = selected.iter().collect();
            if chosen.len() != selected.len() || selected.iter().any(|v| !field.options.contains(v))
            {
                return Err("多选包含重复或模板之外的选项。".into());
            }
            let order: Vec<_> = field
                .options
                .iter()
                .filter(|v| chosen.contains(v))
                .collect();
            entry.multi = Some(serde_json::to_string(&order).map_err(|_| "无法保存多选值。")?);
        }
        "integer" => entry.integer = Some(input.parse::<i64>().map_err(|_| "请填写有效整数。")?),
        "money" => {
            entry.integer = Some(i64::try_from(scaled(input, 2)?).map_err(|_| "金额超出范围。")?)
        }
        "decimal" => {
            let fixed = statistics::fixed(scaled(input, 6)?, 6);
            entry.text = Some(fixed.trim_end_matches('0').trim_end_matches('.').into());
        }
        "date" => {
            date(conn, input)?;
            entry.date = Some(input.into());
        }
        "boolean" if matches!(input, "0" | "1") => entry.integer = Some(i64::from(input == "1")),
        "attachment" => {
            uuid(input)?;
            entry.attachment = Some(input.into());
        }
        _ => return Err("字段值与模板类型不符。".into()),
    }
    Ok(Some(entry))
}

#[derive(Deserialize)]
pub(crate) struct FileInput {
    name: String,
    data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordInput {
    template: String,
    record: Option<(String, String)>,
    number: String,
    date: String,
    kind: String,
    subject: String,
    remarks: String,
    values: Values,
    files: BTreeMap<String, FileInput>,
}

fn save_record(
    store: &crate::storage::LocalStorage,
    conn: &mut Connection,
    input: RecordInput,
) -> Result<String> {
    let number = bounded(&input.number, 80, true)?;
    let remarks = bounded(&input.remarks, 1500, false)?;
    date(conn, &input.date)?;
    if input.kind.is_empty() != input.subject.is_empty() {
        return Err("请核对台账关联档案。".into());
    }
    if !input.subject.is_empty() {
        subject(conn, &input.kind, &input.subject)?;
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let current = template(&tx, &input.template)?;
    if input.record.is_none() && current.status != "active" {
        return Err("请选择当前版本新建记录。".into());
    }
    let definitions = fields(&tx, &input.template)?;
    if input
        .values
        .keys()
        .any(|k| !current.fields.iter().any(|f| f.key == *k))
        || input.files.keys().any(|k| {
            !current
                .fields
                .iter()
                .any(|f| f.key == *k && f.kind == "attachment")
        })
    {
        return Err("输入与台账字段不匹配。".into());
    }
    let resident = (input.kind == "residents").then_some(&input.subject);
    let household = (input.kind == "households").then_some(&input.subject);
    let key = if let Some((key, revision)) = &input.record {
        uuid(key)?;
        let changed=tx.execute(&format!("UPDATE custom_ledger_records SET record_no=?4,record_date=NULLIF(?5,''),resident_id=?6,
            household_id=?7,remarks=NULLIF(?8,''),updated_at={REVISION}
            WHERE id=?1 AND template_id=?2 AND updated_at=?3 AND deleted_at IS NULL"),
            params![key,input.template,revision,number,input.date,resident,household,remarks]).map_err(error)?;
        if changed != 1 {
            return Err("记录已变动，请重新打开后核对。".into());
        }
        key.clone()
    } else {
        let key = id();
        tx.execute("INSERT INTO custom_ledger_records(id,template_id,record_no,record_date,resident_id,household_id,remarks)
            VALUES(?1,?2,?3,NULLIF(?4,''),?5,?6,NULLIF(?7,''))",
            params![key,input.template,number,input.date,resident,household,remarks]).map_err(error)?;
        key
    };
    let mut files = PendingFiles::new(&store.attachments);
    let mut incoming = input.files;
    for (field_id, field) in definitions {
        let prior: Option<String> = tx
            .query_row(
                "SELECT attachment_id FROM custom_ledger_values
            WHERE record_id=?1 AND field_id=?2 AND deleted_at IS NULL",
                params![key, field_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(error)?
            .flatten();
        let value = input
            .values
            .get(&field.key)
            .map(String::as_str)
            .unwrap_or_default();
        let parsed = if let Some(file) = incoming.remove(&field.key) {
            let contents = decode(file.data, 8 * 1024 * 1024)?;
            let attachment = files.put(&tx, &file.name, "application/octet-stream", &contents)?;
            Some(Entry {
                attachment: Some(attachment),
                ..Entry::default()
            })
        } else {
            typed(&tx, &field, value).map_err(|error| format!("{} · {error}", field.label))?
        };
        if let Some(entry) = &parsed {
            if !entry.attachment.is_none()
                && entry.attachment != prior
                && !value.is_empty()
                && entry.attachment.as_deref() == Some(value)
            {
                return Err("台账附件须上传，或保留当前字段的原附件。".into());
            }
            tx.execute(&format!("INSERT INTO custom_ledger_values(id,record_id,field_id,template_id,field_type,
                text_value,integer_value,date_value,multi_value_json,attachment_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                ON CONFLICT(record_id,field_id) DO UPDATE SET text_value=excluded.text_value,integer_value=excluded.integer_value,
                date_value=excluded.date_value,multi_value_json=excluded.multi_value_json,attachment_id=excluded.attachment_id,
                deleted_at=NULL,updated_at={REVISION}"),params![id(),key,field_id,input.template,field.kind,entry.text,entry.integer,entry.date,entry.multi,entry.attachment]).map_err(error)?;
        } else {
            if field.required {
                return Err(format!("请填写必填字段 {}。", field.label));
            }
            tx.execute(
                &format!(
                    "UPDATE custom_ledger_values SET deleted_at={NOW},updated_at={REVISION}
                WHERE record_id=?1 AND field_id=?2 AND deleted_at IS NULL"
                ),
                params![key, field_id],
            )
            .map_err(error)?;
        }
        if let Some(prior) =
            prior.filter(|prior| parsed.as_ref().and_then(|v| v.attachment.as_ref()) != Some(prior))
        {
            tx.execute(
                &format!(
                    "UPDATE attachments SET deleted_at={NOW} WHERE id=?1 AND NOT EXISTS(
                SELECT 1 FROM custom_ledger_values WHERE attachment_id=?1 AND deleted_at IS NULL)"
                ),
                [prior],
            )
            .map_err(error)?;
        }
    }
    audit(
        &tx,
        "ledger",
        if input.record.is_some() {
            "update_record"
        } else {
            "create_record"
        },
        "custom_ledger_records",
        Some(&key),
    )?;
    tx.commit().map_err(error)?;
    files.keep();
    Ok(key)
}

#[tauri::command]
pub(crate) async fn office_ledger_record_save(
    app: tauri::AppHandle,
    input: RecordInput,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            save_record(store, conn, input)
        })
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct Filter {
    template: String,
    query: String,
    from: String,
    to: String,
    archived: bool,
    record: Option<String>,
}

const LIST_WHERE:&str="FROM custom_ledger_records p LEFT JOIN residents r ON r.id=p.resident_id
    LEFT JOIN households h ON h.id=p.household_id
    WHERE p.template_id=?1 AND (?2='' OR instr(p.record_no,?2)>0 OR instr(COALESCE(r.name,h.household_name,''),?2)>0 OR EXISTS(
        SELECT 1 FROM custom_ledger_values v WHERE v.record_id=p.id AND v.deleted_at IS NULL AND
        (instr(v.text_value,?2)>0 OR instr(v.date_value,?2)>0 OR instr(v.multi_value_json,?2)>0)))
    AND (?3='' OR p.record_date>=?3) AND (?4='' OR p.record_date<=?4)
    AND (?6 IS NOT NULL OR (p.deleted_at IS NOT NULL)=?5) AND (?6 IS NULL OR p.id=?6)";
impl Filter {
    fn check(&self, conn: &Connection) -> Result<()> {
        uuid(&self.template)?;
        bounded(&self.query, 100, false)?;
        date(conn, &self.from)?;
        date(conn, &self.to)?;
        if !self.from.is_empty() && !self.to.is_empty() && self.from > self.to {
            return Err("开始日期须早于或等于截止日期。".into());
        }
        Ok(())
    }
    fn params(&self) -> [&dyn rusqlite::ToSql; 6] {
        [
            &self.template,
            &self.query,
            &self.from,
            &self.to,
            &self.archived,
            &self.record,
        ]
    }
}

#[derive(Serialize)]
pub(crate) struct Record {
    pub id: String,
    pub number: String,
    pub date: String,
    pub subject: String,
    pub kind: String,
    pub owner: String,
    pub remarks: String,
    pub revision: String,
    pub archived: bool,
    pub values: Values,
    pub names: Values,
}

fn select_records(
    conn: &Connection,
    filter: &Filter,
    limit: usize,
    offset: u32,
) -> Result<Vec<Record>> {
    filter.check(conn)?;
    let mut stmt=conn.prepare(&format!("SELECT p.id,p.record_no,COALESCE(p.record_date,''),COALESCE(r.name,h.household_name,''),
        CASE WHEN p.resident_id IS NOT NULL THEN 'residents' WHEN p.household_id IS NOT NULL THEN 'households' ELSE '' END,
        COALESCE(p.resident_id,p.household_id,''),COALESCE(p.remarks,''),p.updated_at,p.deleted_at IS NOT NULL
        {LIST_WHERE} ORDER BY p.record_date DESC,p.record_no,p.id LIMIT ?7 OFFSET ?8")).map_err(error)?;
    let limit = limit as i64;
    let mut bind = filter.params().to_vec();
    bind.extend([&limit as &dyn rusqlite::ToSql, &offset]);
    let rows = stmt
        .query_map(bind.as_slice(), |r| {
            Ok(Record {
                id: r.get(0)?,
                number: r.get(1)?,
                date: r.get(2)?,
                subject: r.get(3)?,
                kind: r.get(4)?,
                owner: r.get(5)?,
                remarks: r.get(6)?,
                revision: r.get(7)?,
                archived: r.get(8)?,
                values: Values::new(),
                names: Values::new(),
            })
        })
        .map_err(error)?;
    let mut data = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
    let mut values=conn.prepare("SELECT f.field_key,v.field_type,v.text_value,v.integer_value,v.date_value,v.multi_value_json,
        v.attachment_id,(SELECT original_file_name FROM attachments WHERE id=v.attachment_id)
        FROM custom_ledger_values v JOIN custom_ledger_fields f ON f.id=v.field_id
        WHERE v.record_id=?1 AND v.deleted_at IS NULL").map_err(error)?;
    for row in &mut data {
        let found = values
            .query_map([&row.id], |r| {
                let kind: String = r.get(1)?;
                let val = match kind.as_str() {
                    "integer" | "boolean" => r.get::<_, i64>(3)?.to_string(),
                    "money" => statistics::fixed(i128::from(r.get::<_, i64>(3)?), 2),
                    "date" => r.get(4)?,
                    "multi" => r.get(5)?,
                    "attachment" => r.get(6)?,
                    _ => r.get(2)?,
                };
                Ok((r.get::<_, String>(0)?, val, r.get::<_, Option<String>>(7)?))
            })
            .map_err(error)?;
        for value in found {
            let (field, value, name) = value.map_err(error)?;
            if let Some(name) = name {
                row.names.insert(field.clone(), name);
            }
            row.values.insert(field, value);
        }
    }
    Ok(data)
}

#[derive(Serialize)]
pub(crate) struct Listing {
    rows: Vec<Record>,
    total: i64,
}

#[tauri::command]
pub(crate) fn office_ledger_records(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
    offset: u32,
) -> Result<Listing> {
    access(&state, |_, conn| {
        let rows = select_records(conn, &filter, LIMIT, offset)?;
        let total = conn
            .query_row(
                &format!("SELECT count(*) {LIST_WHERE}"),
                filter.params().as_slice(),
                |r| r.get(0),
            )
            .map_err(error)?;
        Ok(Listing { rows, total })
    })
}

#[tauri::command]
pub(crate) fn office_ledger_archive(
    state: tauri::State<'_, DatabaseState>,
    key: String,
    revision: String,
) -> Result<()> {
    uuid(&key)?;
    access(&state, |_, conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let count = tx
            .execute(
                &format!(
                    "UPDATE custom_ledger_records SET deleted_at={NOW},updated_at={REVISION}
            WHERE id=?1 AND updated_at=?2 AND deleted_at IS NULL"
                ),
                params![key, revision],
            )
            .map_err(error)?;
        if count != 1 {
            return Err("记录已变动，请重新加载。".into());
        }
        audit(
            &tx,
            "ledger",
            "archive_record",
            "custom_ledger_records",
            Some(&key),
        )?;
        tx.commit().map_err(error)
    })
}

fn display(record: &Record, field: &Field) -> String {
    let Some(value) = record.values.get(&field.key) else {
        return String::new();
    };
    match field.kind.as_str() {
        "attachment" => record.names.get(&field.key).cloned().unwrap_or_default(),
        "multi" => serde_json::from_str::<Vec<String>>(value)
            .unwrap_or_default()
            .join("、"),
        "boolean" => if value == "1" { "是" } else { "否" }.into(),
        _ => value.clone(),
    }
}

#[tauri::command]
pub(crate) async fn office_ledger_export(app: tauri::AppHandle, filter: Filter) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |_, conn| {
            let chosen = template(conn, &filter.template)?;
            let rows = select_records(conn, &filter, 10001, 0)?;
            if rows.len() > 10000 {
                return Err("导出范围超过 10,000 条，请添加筛选条件。".into());
            }
            let mut headers = vec!["记录编号", "业务日期", "关联档案", "备注"];
            headers.extend(chosen.fields.iter().map(|f| f.label.as_str()));
            let workbook = crate::specialty::transfer::workbook(
                "自定义台账",
                &headers,
                &[],
                rows.iter().map(|row| {
                    let mut cells = vec![
                        row.number.clone(),
                        row.date.clone(),
                        row.subject.clone(),
                        row.remarks.clone(),
                    ];
                    cells.extend(chosen.fields.iter().map(|field| display(row, field)));
                    cells
                }),
            )?;
            audit(
                conn,
                "ledger",
                "export_workbook",
                "custom_ledger_templates",
                Some(&filter.template),
            )?;
            Ok(workbook)
        })
    })
    .await
}

#[derive(Serialize)]
pub(crate) struct Stats {
    count: usize,
    items: Vec<(String, String)>,
}

#[tauri::command]
pub(crate) fn office_ledger_statistics(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
) -> Result<Stats> {
    access(&state, |_, conn| {
        let chosen = template(conn, &filter.template)?;
        let rows = select_records(conn, &filter, 10001, 0)?;
        if rows.len() > 10000 {
            return Err("统计超过 10,000 条，请添加筛选条件。".into());
        }
        let mut items = Vec::new();
        for field in chosen.fields {
            match field.kind.as_str() {
                "integer" | "money" | "decimal" => {
                    let digits = match field.kind.as_str() {
                        "money" => 2,
                        "decimal" => 6,
                        _ => 0,
                    };
                    let mut sum = 0_i128;
                    for row in &rows {
                        if let Some(value) = row.values.get(&field.key) {
                            sum += if digits == 0 {
                                value.parse::<i128>().map_err(|_| "台账整数数据无效。")?
                            } else {
                                scaled(value, digits)?
                            };
                        }
                    }
                    items.push((
                        format!("{}合计", field.label),
                        statistics::fixed(sum, digits),
                    ));
                }
                "single" | "boolean" => {
                    let choices = if field.kind == "boolean" {
                        vec!["1".into(), "0".into()]
                    } else {
                        field.options
                    };
                    for option in choices {
                        let count = rows
                            .iter()
                            .filter(|r| r.values.get(&field.key) == Some(&option))
                            .count();
                        if count > 0 {
                            let label = if field.kind == "boolean" {
                                if option == "1" {
                                    "是"
                                } else {
                                    "否"
                                }
                            } else {
                                &option
                            };
                            items.push((format!("{} · {label}", field.label), count.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(Stats {
            count: rows.len(),
            items,
        })
    })
}
