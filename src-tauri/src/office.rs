pub(crate) mod archives;
pub(crate) mod documents;
pub(crate) mod ledger;
pub(crate) mod print;
pub(crate) mod statistics;

use crate::{
    attachments::{AttachmentMetadata, AttachmentStore},
    population::{access, Result},
    DatabaseState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;
use zeroize::Zeroizing;

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";
const REVISION: &str = "max(updated_at,strftime('%Y-%m-%dT%H:%M:%fZ',updated_at,'+0.001 seconds'),strftime('%Y-%m-%dT%H:%M:%fZ','now'))";
const LIMIT: usize = 25;
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const PDF: &str = "application/pdf";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn error(error: rusqlite::Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => "编号重复、归属冲突或输入值不符合要求。".into(),
        _ if matches!(error, rusqlite::Error::QueryReturnedNoRows) => {
            "记录不存在、已归档或已变动。".into()
        }
        _ => "本地综合办公操作失败。".into(),
    }
}

fn bounded(value: &str, limit: usize, required: bool) -> Result<&str> {
    let v = value.trim();
    if v.contains('\0') || v.chars().count() > limit || (required && v.is_empty()) {
        Err(format!("请核对必填项及输入长度（最多 {limit} 字）。"))
    } else {
        Ok(v)
    }
}

fn code(value: &str) -> Result<&str> {
    let v = bounded(value, 40, true)?;
    if v.bytes().next().is_some_and(|c| c.is_ascii_alphabetic())
        && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        Ok(v)
    } else {
        Err("代码须以字母开头，仅可用字母、数字和下划线。".into())
    }
}

fn uuid(value: &str) -> Result<Uuid> {
    Uuid::parse_str(value)
        .ok()
        .filter(|v| v.to_string() == value)
        .ok_or_else(|| "记录编号无效。".into())
}

fn date(conn: &Connection, value: &str) -> Result<()> {
    if !value.is_empty()
        && (value.len() != 10
            || !conn
                .query_row("SELECT date(?1,'+0 days') IS ?1", [value], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(error)?)
    {
        return Err("日期须为有效的 YYYY-MM-DD。".into());
    }
    Ok(())
}

fn file_name(value: &str) -> Result<&str> {
    let value = bounded(value, 200, true)?;
    if value.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || value.ends_with('.')
        || value.chars().any(char::is_control)
    {
        return Err("请选择使用有效文件名的文件。".into());
    }
    Ok(value)
}

fn decode(data: String, limit: usize) -> Result<Zeroizing<Vec<u8>>> {
    let data = Zeroizing::new(data);
    if data.len() > limit.div_ceil(3) * 4 {
        return Err("文件超出大小限制。".into());
    }
    let bytes = Zeroizing::new(STANDARD.decode(&*data).map_err(|_| "文件数据无法读取。")?);
    if bytes.is_empty() || bytes.len() > limit {
        return Err("文件为空或超出大小限制。".into());
    }
    Ok(bytes)
}

fn encode(data: &[u8]) -> String {
    STANDARD.encode(data)
}

async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(action)
        .await
        .map_err(|_| "本地后台操作失败。")?
}

fn audit(
    conn: &Connection,
    module: &str,
    action: &str,
    category: &str,
    target: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO operation_logs(id,module,action,outcome,target_type,target_id)
        VALUES(?1,?2,?3,'success',?4,?5)",
        params![id(), module, action, category, target],
    )
    .map_err(error)?;
    Ok(())
}

struct PendingFiles<'a> {
    store: &'a AttachmentStore,
    ids: Vec<Uuid>,
}
impl<'a> PendingFiles<'a> {
    fn new(store: &'a AttachmentStore) -> Self {
        Self {
            store,
            ids: Vec::new(),
        }
    }
    fn put(&mut self, conn: &Connection, name: &str, mime: &str, data: &[u8]) -> Result<String> {
        let name = file_name(name)?;
        let info = self.store.save(data).map_err(|_| "无法加密保存文件。")?;
        self.ids.push(info.id);
        let id = info.id.to_string();
        conn.execute("INSERT INTO attachments(id,original_file_name,storage_path,mime_type,byte_size,encrypted_byte_size,sha256,encrypted_sha256)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id,name,format!("{id}.vma"),mime,info.byte_size as i64,info.encrypted_byte_size as i64,info.sha256,info.encrypted_sha256])
            .map_err(error)?;
        Ok(id)
    }
    fn keep(mut self) {
        self.ids.clear();
    }
}
impl Drop for PendingFiles<'_> {
    fn drop(&mut self) {
        for id in self.ids.drain(..) {
            self.store.discard_unlinked(id);
        }
    }
}

fn read_file(
    conn: &Connection,
    store: &AttachmentStore,
    key: &str,
) -> Result<(String, String, Zeroizing<Vec<u8>>)> {
    let id = uuid(key)?;
    let (name,mime,info)=conn.query_row("SELECT original_file_name,COALESCE(mime_type,''),byte_size,encrypted_byte_size,sha256,encrypted_sha256
        FROM attachments WHERE id=?1 AND deleted_at IS NULL",[key],|r| Ok((
            r.get::<_,String>(0)?,r.get::<_,String>(1)?,
            AttachmentMetadata{id,byte_size:r.get::<_,i64>(2)? as usize,encrypted_byte_size:r.get::<_,i64>(3)? as usize,sha256:r.get(4)?,encrypted_sha256:r.get(5)?},
        ))).map_err(error)?;
    let data = store
        .load(&info)
        .map_err(|_| "附件完整性校验未通过，或加密文件已丢失。")?;
    Ok((name, mime, data))
}

fn subject_table(kind: &str) -> Result<(&'static str, &'static str, &'static str)> {
    match kind {
        "residents" => Ok(("residents", "archive_no", "name")),
        "households" => Ok(("households", "household_no", "household_name")),
        _ => Err("请选择个人或家庭档案。".into()),
    }
}

fn subject(conn: &Connection, kind: &str, key: &str) -> Result<()> {
    uuid(key)?;
    let (table, _, _) = subject_table(kind)?;
    let found = conn
        .query_row(
            &format!("SELECT 1 FROM {table} WHERE id=?1 AND deleted_at IS NULL"),
            [key],
            |r| r.get::<_, u8>(0),
        )
        .optional()
        .map_err(error)?;
    if found.is_none() {
        return Err("档案不存在或已归档。".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct Subject {
    id: String,
    code: String,
    name: String,
}

#[tauri::command]
pub(crate) fn office_subjects(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    query: String,
) -> Result<Vec<Subject>> {
    let query = bounded(&query, 100, false)?;
    let (table, code, label) = subject_table(&kind)?;
    access(&state, |_, conn| {
        let mut stmt=conn.prepare(&format!("SELECT id,{code},{label} FROM {table}
            WHERE deleted_at IS NULL AND (?1='' OR instr({code},?1)>0 OR instr({label},?1)>0) ORDER BY {code},id LIMIT {LIMIT}")).map_err(error)?;
        let rows = stmt
            .query_map([query], |r| {
                Ok(Subject {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                })
            })
            .map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    })
}
