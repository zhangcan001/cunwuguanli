use super::{access, required, sql_error, Result};
use crate::{attachments::AttachmentMetadata, DatabaseState};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection};
use serde::Serialize;
use uuid::Uuid;
use zeroize::Zeroizing;

fn max_file(kind: &str) -> usize {
    if kind == "engineering_projects" {
        crate::attachments::MAX_CLEAR_SIZE
    } else {
        8 * 1024 * 1024
    }
}

#[derive(Serialize)]
pub struct ArchiveFile {
    id: String,
    name: String,
    size: u32,
    created_at: String,
}

fn verify_owner(conn: &Connection, kind: &str, owner: &str, write: bool) -> Result<()> {
    let (table, active) = match kind {
        "residents" => ("residents", true),
        "households" => ("households", true),
        _ => (
            crate::specialty::attachment_owner(kind).ok_or("附件归属类型无效。")?,
            write,
        ),
    };
    let condition = if active {
        " AND deleted_at IS NULL"
    } else {
        ""
    };
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id=?1{condition})");
    if !conn
        .query_row(&sql, [owner], |r| r.get::<_, bool>(0))
        .map_err(sql_error)?
    {
        return Err("附件所属档案不存在。".into());
    }
    Ok(())
}

#[tauri::command]
pub fn archive_file_list(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    owner: String,
) -> Result<Vec<ArchiveFile>> {
    access(&state, |_, conn| {
        verify_owner(conn, &kind, &owner, false)?;
        let mut stmt = conn
            .prepare(
                "SELECT id,original_file_name,byte_size,created_at FROM attachments
        WHERE owner_type=?1 AND owner_id=?2 AND deleted_at IS NULL ORDER BY created_at DESC,id",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(params![kind, owner], |r| {
                Ok(ArchiveFile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    size: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
    })
}

#[tauri::command]
pub fn archive_file(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    owner: String,
    name: String,
    data: String,
) -> Result<()> {
    let name = required(&name, 255)?;
    if name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
        || name == "."
        || name == ".."
    {
        return Err("附件文件名无效。".into());
    }
    let data = Zeroizing::new(data);
    let limit = max_file(&kind);
    if data.len() > limit.div_ceil(3) * 4 {
        return Err(format!("单个附件上限为 {} MiB。", limit / (1024 * 1024)));
    }
    let clear = Zeroizing::new(STANDARD.decode(&*data).map_err(|_| "附件数据无效。")?);
    if clear.len() > limit {
        return Err(format!("单个附件上限为 {} MiB。", limit / (1024 * 1024)));
    }
    access(&state, |store, conn| {
        verify_owner(conn, &kind, &owner, true)?;
        let info = store
            .attachments
            .save(&clear)
            .map_err(|_| "附件无法加密保存。")?;
        let id = info.id.to_string();
        let write=conn.execute("INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,byte_size,
            encrypted_byte_size,sha256,encrypted_sha256) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id,kind,owner,name,format!("{id}.vma"),info.byte_size as i64,info.encrypted_byte_size as i64,info.sha256,info.encrypted_sha256]);
        if let Err(error) = write {
            store.attachments.discard_unlinked(info.id);
            return Err(sql_error(error));
        }
        Ok(())
    })
}

#[tauri::command]
pub fn archive_file_read(
    state: tauri::State<'_, DatabaseState>,
    kind: String,
    owner: String,
    id: String,
) -> Result<String> {
    access(&state, |store, conn| {
        verify_owner(conn, &kind, &owner, false)?;
        let uuid = Uuid::parse_str(&id).map_err(|_| "附件编号无效。")?;
        let info = conn
            .query_row(
                "SELECT byte_size,encrypted_byte_size,sha256,encrypted_sha256 FROM attachments
            WHERE id=?1 AND owner_type=?2 AND owner_id=?3 AND deleted_at IS NULL",
                params![id, kind, owner],
                |r| {
                    Ok(AttachmentMetadata {
                        id: uuid,
                        byte_size: r.get::<_, u32>(0)? as usize,
                        encrypted_byte_size: r.get::<_, u32>(1)? as usize,
                        sha256: r.get(2)?,
                        encrypted_sha256: r.get(3)?,
                    })
                },
            )
            .map_err(sql_error)?;
        if info.byte_size > max_file(&kind) {
            return Err("该附件超过当前导出单文件上限。".into());
        }
        let clear = store
            .attachments
            .load(&info)
            .map_err(|_| "附件无法读取或完整性校验失败。")?;
        Ok(STANDARD.encode(&*clear))
    })
}

#[tauri::command]
pub fn archive_project_file_void(
    state: tauri::State<'_, DatabaseState>,
    owner: String,
    id: String,
) -> Result<()> {
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(sql_error)?;
        verify_owner(&tx, "engineering_projects", &owner, true)?;
        let updated = tx.execute(
            "UPDATE attachments SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
             WHERE id=?1 AND owner_type='engineering_projects' AND owner_id=?2 AND deleted_at IS NULL",
            params![id, owner],
        ).map_err(sql_error)?;
        if updated != 1 {
            return Err("该项目资料已作废，或不属于此项目。".into());
        }
        crate::system::audit(&tx, "projects", "void_attachment", "success", None)?;
        tx.commit().map_err(sql_error)
    })
}
