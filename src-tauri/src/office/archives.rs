use super::*;

const SOURCES:&str="WITH sources(attachment_id,kind,entity,record,source_label) AS (
    SELECT id,'business',owner_type,owner_id,COALESCE(
        CASE owner_type WHEN 'residents' THEN (SELECT name FROM residents WHERE id=a.owner_id)
        WHEN 'households' THEN (SELECT household_name FROM households WHERE id=a.owner_id)
        WHEN 'engineering_projects' THEN (SELECT name FROM engineering_projects WHERE id=a.owner_id) END,'')
       FROM attachments a WHERE owner_type IS NOT NULL AND deleted_at IS NULL
    UNION ALL SELECT template_attachment_id,'template','document_templates',id,name FROM document_templates
    UNION ALL SELECT o.attachment_id,'document','generated_documents',d.id,d.title FROM generated_document_outputs o
        JOIN generated_documents d ON d.id=o.document_id
    UNION ALL SELECT v.attachment_id,'ledger','custom_ledger_records',r.id,t.name || ' / ' || r.record_no
        FROM custom_ledger_values v JOIN custom_ledger_records r ON r.id=v.record_id
        JOIN custom_ledger_templates t ON t.id=r.template_id WHERE v.attachment_id IS NOT NULL AND v.deleted_at IS NULL
)";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Item {
    id: String,
    name: String,
    mime: String,
    bytes: i64,
    date: String,
    kind: String,
    entity: String,
    owner: String,
    source: String,
    url: Option<String>,
}

fn read_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    let kind: String = row.get(5)?;
    let entity: String = row.get(6)?;
    let owner: String = row.get(7)?;
    let mut source: String = row.get(8)?;
    let url = match kind.as_str() {
        "business" if matches!(entity.as_str(), "residents" | "households") => {
            Some(format!("/{entity}?record={owner}"))
        }
        "business" => crate::specialty::archive_route(&entity, &owner).map(|(name, path)| {
            if source.is_empty() {
                source = name.into();
            }
            path
        }),
        "template" => Some(format!("/documents?template={owner}")),
        "document" => Some(format!("/documents?record={owner}")),
        "ledger" => Some(format!("/ledgers?record={owner}")),
        _ => None,
    };
    Ok(Item {
        id: row.get(0)?,
        name: row.get(1)?,
        mime: row.get(2)?,
        bytes: row.get(3)?,
        date: row.get(4)?,
        kind,
        entity,
        owner,
        source,
        url,
    })
}

#[tauri::command]
pub(crate) fn office_archive_list(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    query: String,
    offset: u32,
) -> Result<Vec<Item>> {
    let query = bounded(&query, 100, false)?;
    if !matches!(
        kind.as_str(),
        "" | "business" | "template" | "document" | "ledger"
    ) {
        return Err("资料分类无效。".into());
    }
    access(&state, |_, conn| {
        let mut stmt=conn.prepare(&format!("{SOURCES}
            SELECT a.id,a.original_file_name,COALESCE(a.mime_type,''),a.byte_size,a.created_at,s.kind,s.entity,s.record,s.source_label
            FROM sources s JOIN attachments a ON a.id=s.attachment_id WHERE a.deleted_at IS NULL
            AND (?1='' OR s.kind=?1) AND (?2='' OR instr(a.original_file_name,?2)>0 OR instr(s.source_label,?2)>0)
            ORDER BY a.created_at DESC,a.id LIMIT {LIMIT} OFFSET ?3")).map_err(error)?;
        let rows = stmt
            .query_map(params![kind, query, offset], read_item)
            .map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    })
}

#[derive(Serialize)]
pub(crate) struct FileData {
    pub name: String,
    pub mime: String,
    pub data: String,
}

pub(super) fn linked_file(
    conn: &Connection,
    store: &AttachmentStore,
    key: &str,
) -> Result<FileData> {
    uuid(key)?;
    let known = conn
        .query_row(
            &format!("{SOURCES} SELECT EXISTS(SELECT 1 FROM sources WHERE attachment_id=?1)"),
            [key],
            |r| r.get::<_, bool>(0),
        )
        .map_err(error)?;
    if !known {
        return Err("未找到归属有效的资料。".into());
    }
    let (name, mime, data) = read_file(conn, store, key)?;
    Ok(FileData {
        name,
        mime,
        data: encode(&data),
    })
}

#[tauri::command]
pub(crate) async fn office_archive_read(app: tauri::AppHandle, key: String) -> Result<FileData> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            linked_file(conn, &store.attachments, &key)
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn office_validate_word(data: String) -> Result<()> {
    documents::check_word(&decode(data, 8 * 1024 * 1024)?)
}
