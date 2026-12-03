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
    voided_at: Option<String>,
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
    voided: Option<bool>,
) -> Result<Vec<ArchiveFile>> {
    let voided = voided.unwrap_or(false);
    if voided && kind != "engineering_projects" {
        return Err("作废资料查询仅适用于项目。".into());
    }
    access(&state, |_, conn| {
        verify_owner(conn, &kind, &owner, false)?;
        let mut stmt = conn
            .prepare(
                "SELECT id,original_file_name,byte_size,created_at,deleted_at FROM attachments
        WHERE owner_type=?1 AND owner_id=?2 AND (deleted_at IS NOT NULL)=?3 ORDER BY created_at DESC,id",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(params![kind, owner, voided], |r| {
                Ok(ArchiveFile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    size: r.get(2)?,
                    created_at: r.get(3)?,
                    voided_at: r.get(4)?,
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

fn restore_project_file(
    store: &crate::storage::LocalStorage,
    conn: &mut Connection,
    owner: &str,
    id: &str,
) -> Result<()> {
    let tx = conn.transaction().map_err(sql_error)?;
    verify_owner(&tx, "engineering_projects", owner, true)?;
    let uuid = Uuid::parse_str(id).map_err(|_| "附件编号无效。")?;
    let (info, name)=tx.query_row(
        "SELECT byte_size,encrypted_byte_size,sha256,encrypted_sha256,original_file_name
         FROM attachments WHERE id=?1 AND owner_type='engineering_projects' AND owner_id=?2 AND deleted_at IS NOT NULL",
        params![id,owner],|r|Ok((AttachmentMetadata{id:uuid,byte_size:r.get::<_,u32>(0)? as usize,
            encrypted_byte_size:r.get::<_,u32>(1)? as usize,sha256:r.get(2)?,encrypted_sha256:r.get(3)?},r.get::<_,String>(4)?))
    ).map_err(|_|"没有找到该项目已作废的资料。")?;
    let duplicate:bool=tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM attachments WHERE owner_type='engineering_projects' AND owner_id=?1
         AND deleted_at IS NULL AND original_file_name=?2 AND sha256=?3)",params![owner,name,info.sha256],|r|r.get(0)
    ).map_err(sql_error)?;
    if duplicate {
        return Err("已有同名且内容相同的有效资料。请先核对，不重复恢复。".into());
    }
    store
        .attachments
        .load(&info)
        .map_err(|_| "资料完整性或认证校验失败，原记录仍保持作废。")?;
    let changed=tx.execute("UPDATE attachments SET deleted_at=NULL WHERE id=?1 AND owner_type='engineering_projects'
        AND owner_id=?2 AND deleted_at IS NOT NULL",params![id,owner]).map_err(sql_error)?;
    if changed != 1 {
        return Err("资料状态发生变化，请重新打开项目。".into());
    }
    crate::system::audit(&tx, "projects", "restore_attachment", "success", Some(id))?;
    tx.commit().map_err(sql_error)
}

#[tauri::command]
pub fn archive_project_file_restore(
    state: tauri::State<'_, DatabaseState>,
    owner: String,
    id: String,
    confirmed: bool,
) -> Result<()> {
    if !confirmed {
        return Err("请先确认恢复所选资料。".into());
    }
    access(&state, |store, conn| {
        restore_project_file(store, conn, &owner, &id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p11_restore_project_file_checks_owner_and_authenticated_payload() {
        let temp = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(temp.path()).unwrap();
        let mut db = store.connection.lock().unwrap();
        let (one, two) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
        db.execute(
            "INSERT INTO engineering_projects(id,project_no,name,location,construction_content,status) VALUES(?1,'P11-E1','合成一','合成地点','归档','active'),(?2,'P11-E2','合成二','合成地点','归档','active')",
            params![one, two],
        )
        .unwrap();
        let info = store.attachments.save(b"synthetic project file").unwrap();
        let id = info.id.to_string();
        db.execute("INSERT INTO attachments(id,owner_type,owner_id,original_file_name,storage_path,byte_size,
            encrypted_byte_size,sha256,encrypted_sha256,deleted_at) VALUES(?1,'engineering_projects',?2,'synthetic.txt',?3,
            ?4,?5,?6,?7,'2026-01-01T00:00:00.000Z')",params![id,one,format!("{id}.vma"),info.byte_size as i64,info.encrypted_byte_size as i64,info.sha256,info.encrypted_sha256]).unwrap();
        assert!(restore_project_file(&store, &mut db, &two, &id).is_err());
        let path = store.attachments.path(info.id);
        let original = std::fs::read(&path).unwrap();
        let mut altered = original.clone();
        let last = altered.len() - 1;
        altered[last] ^= 1;
        std::fs::write(&path, altered).unwrap();
        assert!(restore_project_file(&store, &mut db, &one, &id).is_err());
        assert!(db
            .query_row(
                "SELECT deleted_at IS NOT NULL FROM attachments WHERE id=?1",
                [&id],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        std::fs::write(&path, original).unwrap();
        restore_project_file(&store, &mut db, &one, &id).unwrap();
        assert!(restore_project_file(&store, &mut db, &one, &id).is_err());
        assert!(db
            .query_row(
                "SELECT deleted_at IS NULL FROM attachments WHERE id=?1",
                [&id],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
    }
}
