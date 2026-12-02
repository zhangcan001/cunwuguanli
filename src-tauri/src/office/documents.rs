#[cfg(test)]
mod tests;

use super::*;
use quick_xml::{events::Event, Reader};
use rusqlite::TransactionBehavior;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};

const WORD_LIMIT: usize = 8 * 1024 * 1024;
const EXPANDED_LIMIT: usize = 26 * 1024 * 1024;

pub(super) fn check_word(bytes: &[u8]) -> Result<()> {
    let bad = "DOCX 结构无效或含不支持的内容。";
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad)?;
    if zip.len() > 512 {
        return Err("DOCX 包含过多内容部件。".into());
    }
    let mut left = EXPANDED_LIMIT;
    let mut entries = BTreeSet::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| bad)?;
        let name = entry.name().map_err(|_| bad)?.to_ascii_lowercase();
        if name.starts_with('/')
            || name.contains(['\\', ':'])
            || name.split('/').any(|p| p == ".." || p == ".")
            || !entries.insert(name.clone())
            || name.contains("vbaproject")
            || name.contains("/embeddings/")
            || name.contains("/activex/")
            || name.ends_with(".svg")
            || name.ends_with(".html")
            || name.ends_with(".htm")
            || name.contains("customui")
        {
            return Err("模板含外部对象、宏、活动内容或不安全路径。".into());
        }
        let mut data = Zeroizing::new(Vec::new());
        (&mut entry)
            .take(left as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|_| bad)?;
        left = left
            .checked_sub(data.len())
            .ok_or("DOCX 展开后的内容超过 26 MiB。")?;
        if name.ends_with(".xml") || name.ends_with(".rels") {
            if std::str::from_utf8(&data).is_err() {
                return Err("模板 XML 须为 UTF-8。".into());
            }
            check_xml(&data)?;
        }
    }
    if !entries.contains("[content_types].xml")
        || !entries.contains("word/document.xml")
        || !entries.contains("_rels/.rels")
    {
        return Err("请选择 Word DOCX 模板。".into());
    }
    Ok(())
}

fn check_xml(bytes: &[u8]) -> Result<()> {
    let mut reader = Reader::from_reader(bytes);
    loop {
        match reader.read_event().map_err(|_| "DOCX XML 无法解析。")? {
            Event::Eof => return Ok(()),
            Event::DocType(_) => return Err("模板禁止使用 XML 外部实体。".into()),
            Event::Start(node) | Event::Empty(node) => {
                let local = node.local_name();
                match local.as_ref() {
                    "altChunk" | "oleObject" | "OLEObject" | "object" | "control" | "script"
                    | "svgBlip" | "embedRegular" | "embedBold" | "embedItalic"
                    | "embedBoldItalic" | "instrText" | "fldSimple" => {
                        return Err(
                            "模板含嵌入对象、字体或动态域，请另存为常规 DOCX 后重试。".into()
                        )
                    }
                    _ => {}
                }
                for attr in node.attributes() {
                    let attr = attr.map_err(|_| "DOCX XML 属性无效。")?;
                    let key = attr.key.local_name();
                    if matches!(key.as_ref(), "TargetMode" | "Target") {
                        let value = attr
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| "DOCX 关系无效。")?;
                        let value = value.trim();
                        if key.as_ref() == "TargetMode" && !value.eq_ignore_ascii_case("Internal")
                            || key.as_ref() == "Target"
                                && (value.contains([':', '\\', '%']) || value.starts_with("//"))
                        {
                            return Err("模板含外部链接或非本地关系。".into());
                        }
                    }
                    if key.as_ref() == "ContentType" {
                        let value = attr
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| "DOCX content type is invalid.")?;
                        if value.to_ascii_lowercase().contains("macroenabled") {
                            return Err("模板含可执行宏。".into());
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

const SOURCES: &[(&str, &str)] = &[
    ("manual", "手工填写"),
    ("title", "文书标题"),
    ("document_no", "文书编号"),
    ("today", "生成日期"),
    ("resident_name", "个人姓名"),
    ("resident_no", "个人档案编号"),
    ("resident_address", "个人现住址"),
    ("resident_birth", "个人出生日期"),
    ("household_name", "家庭名称"),
    ("household_no", "家庭档案编号"),
    ("household_address", "家庭住址"),
    ("household_head", "家庭当前户主"),
];

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Variable {
    pub key: String,
    pub label: String,
    pub source: String,
    pub required: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Template {
    id: String,
    name: String,
    category: String,
    revision: i64,
    output_type: String,
    status: String,
    variables: Vec<Variable>,
}

fn read_template(row: &rusqlite::Row<'_>) -> rusqlite::Result<(Template, String)> {
    let json: String = row.get(6)?;
    let variables: BTreeMap<String, Variable> = serde_json::from_str(&json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(6, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok((
        Template {
            id: row.get(0)?,
            name: row.get(1)?,
            category: row.get(2)?,
            revision: row.get(3)?,
            output_type: row.get(4)?,
            status: row.get(5)?,
            variables: variables.into_values().collect(),
        },
        row.get(7)?,
    ))
}

const TEMPLATE_SQL:&str="SELECT id,name,category,revision,output_type,status,variables_json,template_attachment_id FROM document_templates";

#[tauri::command]
pub(crate) fn office_document_sources() -> &'static [(&'static str, &'static str)] {
    SOURCES
}

#[tauri::command]
pub(crate) fn office_templates(
    state: tauri::State<'_, DatabaseState>,
    query: String,
    offset: u32,
    record: Option<String>,
) -> Result<Vec<Template>> {
    let query = bounded(&query, 100, false)?;
    access(&state, |_, conn| {
        let mut stmt = conn
            .prepare(&format!(
                "{TEMPLATE_SQL} WHERE deleted_at IS NULL
            AND (?3 IS NULL OR id=?3) AND (?1='' OR instr(name,?1)>0 OR instr(category,?1)>0)
            ORDER BY category,name,revision DESC LIMIT {LIMIT} OFFSET ?2"
            ))
            .map_err(error)?;
        let rows = stmt
            .query_map(params![query, offset, record], |r| Ok(read_template(r)?.0))
            .map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewTemplate {
    name: String,
    category: String,
    output_type: String,
    filename: String,
    data: String,
    variables: Vec<Variable>,
}

fn save_template(
    store: &crate::storage::LocalStorage,
    conn: &mut Connection,
    input: NewTemplate,
) -> Result<String> {
    let name = bounded(&input.name, 110, true)?;
    let category = bounded(&input.category, 60, true)?;
    if !matches!(input.output_type.as_str(), "docx" | "pdf" | "both") || input.variables.len() > 40
    {
        return Err("请选择输出格式，模板最多允许 40 个变量。".into());
    }
    let mut vars = BTreeMap::new();
    for mut item in input.variables {
        item.key = code(&item.key)?.into();
        item.label = bounded(&item.label, 80, true)?.into();
        if !SOURCES.iter().any(|(key, _)| *key == item.source)
            || vars.insert(item.key.clone(), item).is_some()
        {
            return Err("模板变量重复或取值来源无效。".into());
        }
    }
    let json = serde_json::to_string(&vars).map_err(|_| "无法保存变量。")?;
    let data = decode(input.data, WORD_LIMIT)?;
    check_word(&data)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let revision:i64=tx.query_row("SELECT COALESCE(max(revision),0)+1 FROM document_templates WHERE category=?1 AND name=?2",
        params![category,name],|r|r.get(0)).map_err(error)?;
    let mut attachments = PendingFiles::new(&store.attachments);
    let attachment = attachments.put(&tx, &input.filename, DOCX, &data)?;
    let id = id();
    tx.execute(
        &format!(
            "UPDATE document_templates SET status='superseded',updated_at={REVISION}
        WHERE category=?1 AND name=?2 AND status='active'"
        ),
        params![category, name],
    )
    .map_err(error)?;
    tx.execute("INSERT INTO document_templates(id,name,category,template_attachment_id,output_type,variables_json,status,revision)
        VALUES(?1,?2,?3,?4,?5,?6,'active',?7)",params![id,name,category,attachment,input.output_type,json,revision]).map_err(error)?;
    audit(
        &tx,
        "documents",
        "save_template",
        "document_templates",
        Some(&id),
    )?;
    tx.commit().map_err(error)?;
    attachments.keep();
    Ok(id)
}

#[tauri::command]
pub(crate) async fn office_template_save(
    app: tauri::AppHandle,
    input: NewTemplate,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            save_template(store, conn, input)
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftRequest {
    template: String,
    kind: String,
    subject: String,
    title: String,
    number: String,
}

fn request(conn: &Connection, data: &DraftRequest) -> Result<(Template, String)> {
    uuid(&data.template)?;
    bounded(&data.title, 140, true)?;
    file_name(bounded(&data.number, 80, true)?)?;
    if data.kind.is_empty() != data.subject.is_empty() {
        return Err("请核对文书关联档案。".into());
    }
    if !data.kind.is_empty() {
        subject(conn, &data.kind, &data.subject)?;
    }
    conn.query_row(
        &format!("{TEMPLATE_SQL} WHERE id=?1 AND deleted_at IS NULL AND status='active'"),
        [&data.template],
        read_template,
    )
    .map_err(error)
}

#[derive(Serialize)]
pub(crate) struct Draft {
    template: Template,
    data: String,
    values: BTreeMap<String, String>,
}

fn prepare(
    store: &crate::storage::LocalStorage,
    conn: &Connection,
    input: DraftRequest,
) -> Result<Draft> {
    let (template, key) = request(conn, &input)?;
    let (_, _, data) = read_file(conn, &store.attachments, &key)?;
    check_word(&data)?;
    let mut values = BTreeMap::new();
    let mut fields = BTreeMap::new();
    fields.insert("title", input.title.trim().to_owned());
    fields.insert("document_no", input.number.trim().to_owned());
    fields.insert(
        "today",
        conn.query_row("SELECT date('now','localtime')", [], |row| row.get(0))
            .map_err(error)?,
    );
    let (keys,sql):(&[&str],&str)=match input.kind.as_str(){
        "residents"=>(&["resident_name","resident_no","resident_address","resident_birth"],
            "SELECT name,archive_no,current_address,birth_date FROM residents WHERE id=?1"),
        "households"=>(&["household_name","household_no","household_address","household_head"],
            "SELECT h.household_name,h.household_no,h.address,(SELECT r.name FROM household_members m JOIN residents r ON r.id=m.resident_id
                WHERE m.household_id=h.id AND m.is_current=1 AND m.is_head=1 AND m.deleted_at IS NULL AND r.deleted_at IS NULL)
             FROM households h WHERE h.id=?1"),
        _=>(&[],""),
    };
    if !keys.is_empty() {
        let selected = conn
            .query_row(sql, [&input.subject], |r| {
                (0..keys.len())
                    .map(|i| r.get::<_, Option<String>>(i))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(error)?;
        for (key, value) in keys.iter().zip(selected) {
            if let Some(value) = value {
                fields.insert(key, value);
            }
        }
    }
    for field in &template.variables {
        values.insert(
            field.key.clone(),
            fields
                .get(field.source.as_str())
                .cloned()
                .unwrap_or_default(),
        );
    }
    Ok(Draft {
        template,
        data: encode(&data),
        values,
    })
}

#[tauri::command]
pub(crate) async fn office_document_prepare(
    app: tauri::AppHandle,
    input: DraftRequest,
) -> Result<Draft> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            prepare(store, conn, input)
        })
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct NewDocument {
    pub input: DraftRequest,
    docx: Option<String>,
    pdf: Option<String>,
}

fn archive(
    store: &crate::storage::LocalStorage,
    conn: &mut Connection,
    data: NewDocument,
) -> Result<String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let (template, _) = request(&tx, &data.input)?;
    let docx = data.docx.map(|data| decode(data, WORD_LIMIT)).transpose()?;
    let pdf = data
        .pdf
        .map(|data| decode(data, 16 * 1024 * 1024))
        .transpose()?;
    if docx.is_some() != matches!(template.output_type.as_str(), "docx" | "both")
        || pdf.is_some() != matches!(template.output_type.as_str(), "pdf" | "both")
    {
        return Err("请先生成模板设置要求的 Word 或 PDF 文件。".into());
    }
    if let Some(word) = &docx {
        check_word(word)?;
    }
    if pdf.as_ref().is_some_and(|p| {
        !p.starts_with(b"%PDF-")
            || !p
                .iter()
                .rev()
                .take(32)
                .copied()
                .collect::<Vec<_>>()
                .windows(5)
                .any(|p| p == b"FOE%%")
    }) {
        return Err("PDF 文件不完整。".into());
    }
    let key = id();
    let number = data.input.number.trim();
    let resident = (data.input.kind == "residents").then_some(&data.input.subject);
    let household = (data.input.kind == "households").then_some(&data.input.subject);
    tx.execute("INSERT INTO generated_documents(id,template_id,document_no,title,resident_id,household_id) VALUES(?1,?2,?3,?4,?5,?6)",
        params![key,template.id,number,data.input.title.trim(),resident,household]).map_err(error)?;
    let mut attachments = PendingFiles::new(&store.attachments);
    for (format, mime, bytes) in [("docx", DOCX, docx), ("pdf", PDF, pdf)] {
        if let Some(bytes) = bytes {
            let attachment = attachments.put(&tx, &format!("{number}.{format}"), mime, &bytes)?;
            tx.execute("INSERT INTO generated_document_outputs(id,document_id,format,attachment_id) VALUES(?1,?2,?3,?4)",
                params![id(),key,format,attachment]).map_err(error)?;
        }
    }
    audit(
        &tx,
        "documents",
        "archive_outputs",
        "generated_documents",
        Some(&key),
    )?;
    tx.commit().map_err(error)?;
    attachments.keep();
    Ok(key)
}

#[tauri::command]
pub(crate) async fn office_document_archive(
    app: tauri::AppHandle,
    data: NewDocument,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            archive(store, conn, data)
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Generated {
    id: String,
    title: String,
    number: String,
    generated_at: String,
    template: String,
    subject: String,
    kind: String,
    subject_id: String,
    docx: Option<String>,
    pdf: Option<String>,
}

#[tauri::command]
pub(crate) fn office_documents(
    state: tauri::State<'_, DatabaseState>,
    query: String,
    offset: u32,
    record: Option<String>,
) -> Result<Vec<Generated>> {
    let query = bounded(&query, 100, false)?;
    access(&state, |_, conn| {
        let mut stmt=conn.prepare("SELECT d.id,d.title,d.document_no,d.generated_at,t.name || ' v' || t.revision,
            COALESCE(r.name,h.household_name,''),CASE WHEN d.resident_id IS NOT NULL THEN 'residents' WHEN d.household_id IS NOT NULL THEN 'households' ELSE '' END,
            COALESCE(d.resident_id,d.household_id,''),(SELECT attachment_id FROM generated_document_outputs WHERE document_id=d.id AND format='docx'),
            (SELECT attachment_id FROM generated_document_outputs WHERE document_id=d.id AND format='pdf')
            FROM generated_documents d JOIN document_templates t ON t.id=d.template_id
            LEFT JOIN residents r ON r.id=d.resident_id LEFT JOIN households h ON h.id=d.household_id
            WHERE d.deleted_at IS NULL AND (?3 IS NULL OR d.id=?3) AND (?1='' OR instr(d.title,?1)>0 OR instr(d.document_no,?1)>0)
            ORDER BY d.generated_at DESC,d.id LIMIT 25 OFFSET ?2").map_err(error)?;
        let rows = stmt
            .query_map(params![query, offset, record], |r| {
                Ok(Generated {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    number: r.get(2)?,
                    generated_at: r.get(3)?,
                    template: r.get(4)?,
                    subject: r.get(5)?,
                    kind: r.get(6)?,
                    subject_id: r.get(7)?,
                    docx: r.get(8)?,
                    pdf: r.get(9)?,
                })
            })
            .map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    })
}
