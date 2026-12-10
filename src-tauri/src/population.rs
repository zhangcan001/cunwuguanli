pub(crate) mod archive_numbers;
pub(crate) mod files;
pub(crate) mod households;
pub(crate) mod identity;
pub(crate) mod residents;
pub(crate) mod timeline;

use crate::{security::Secret, storage::LocalStorage, DatabaseState};
use rusqlite::{Connection, Error, ErrorCode};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

pub(crate) struct PopulationKeys {
    pub fields: Secret,
    pub fingerprints: Secret,
}

pub(crate) type Result<T> = std::result::Result<T, String>;

pub(crate) fn sql_error(error: Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => "档案编号、证件或家庭关系与现有资料冲突。".into(),
        _ if matches!(error, Error::QueryReturnedNoRows) => "找不到该档案，可能已被移除。".into(),
        _ => "本地档案操作失败，请重试。".into(),
    }
}

pub(crate) fn access<T>(
    state: &DatabaseState,
    action: impl FnOnce(&LocalStorage, &mut Connection) -> Result<T>,
) -> Result<T> {
    let store = state
        .as_ref()
        .map_err(|_| "本地加密数据库不可用。".to_string())?;
    let mut conn = store
        .connection
        .lock()
        .map_err(|_| "暂时无法访问本地数据库。".to_string())?;
    if store
        .restore_pending
        .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err("恢复已通过验证。请重启软件以启用恢复的数据。".into());
    }
    action(store, &mut conn)
}

pub(crate) async fn access_background<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&LocalStorage, &mut Connection) -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || access(&app.state::<DatabaseState>(), action))
        .await
        .map_err(|_| "读取本地档案失败，请重试。".to_string())?
}

fn bounded(value: &str, max: usize) -> Result<&str> {
    let value = value.trim();
    if value.contains('\0') || value.chars().count() > max {
        return Err("输入过长或含无效字符。".into());
    }
    Ok(value)
}

fn required(value: &str, max: usize) -> Result<&str> {
    let value = bounded(value, max)?;
    if value.is_empty() {
        return Err("请填写必填字段。".into());
    }
    Ok(value)
}

fn local_date(conn: &Connection) -> Result<String> {
    conn.query_row("SELECT date('now','localtime')", [], |row| row.get(0))
        .map_err(sql_error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRow {
    id: String,
    number: String,
    name: String,
    status: String,
    secondary: Option<String>,
    address: Option<String>,
    birth_date: Option<String>,
    age: Option<i64>,
    member_count: Option<i64>,
    gender: Option<String>,
    residence_status: Option<String>,
    id_mask: Option<String>,
    phone_mask: Option<String>,
}

#[derive(Serialize)]
pub struct ArchivePage {
    rows: Vec<ArchiveRow>,
    more: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOptions {
    age_min: Option<u16>,
    age_max: Option<u16>,
    by_name: Option<bool>,
}
#[tauri::command]
pub async fn archive_list(
    app: AppHandle,
    kind: String,
    query: String,
    status: String,
    page: u32,
    options: Option<ListOptions>,
) -> Result<ArchivePage> {
    access_background(app, move |store, conn| {
        let q = bounded(&query, 100)?;
        let offset = i64::from(page) * 25;
        let options = options.unwrap_or_default();
        if matches!((options.age_min, options.age_max), (Some(min),Some(max)) if min>max) {
            return Err("最小年龄须小于或等于最大年龄。".into());
        }
        let mut rows = match kind.as_str() {
            "residents" => {
                residents::list(conn, &store.population_keys, q, &status, offset, &options)?
            }
            "households" => households::list(conn, q, &status, offset, &options)?,
            _ => return Err("档案类型无效。".into()),
        };
        let more = rows.len() > 25;
        rows.truncate(25);
        Ok(ArchivePage { rows, more })
    })
    .await
}

#[cfg(test)]
mod tests;
