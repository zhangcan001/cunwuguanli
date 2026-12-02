#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod database;
#[cfg(test)]
mod database_tests;
mod security;
mod storage;

use serde::Serialize;
use tauri::{Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageStatus {
    cipher_version: String,
    schema_version: i64,
}

type DatabaseState = Result<storage::LocalStorage, ()>;

#[tauri::command]
fn storage_status(storage: State<'_, DatabaseState>) -> Result<StorageStatus, &'static str> {
    let store = storage
        .inner()
        .as_ref()
        .map_err(|_| "本地数据未能安全打开。请检查是否已启动应用，或查看数据目录权限。")?;
    let conn = store
        .connection
        .lock()
        .map_err(|_| "暂时无法访问本地数据库。")?;
    let schema_version = database::schema_version(&conn).map_err(|_| "无法读取数据库版本。")?;
    Ok(StorageStatus {
        cipher_version: store.cipher_version.clone(),
        schema_version,
    })
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(not(feature = "p0-fixture"))]
            let path = app.path().local_data_dir()?.join("VillageManagement");
            #[cfg(feature = "p0-fixture")]
            let path = std::env::var_os("VILLAGE_P0_DATA_DIR")
                .map(std::path::PathBuf::from)
                .ok_or_else(|| {
                    std::io::Error::other("VILLAGE_P0_DATA_DIR is required for a fixture build")
                })?;
            let store = storage::LocalStorage::initialize(&path).map_err(|_| ());
            app.manage(store);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![storage_status])
        .run(tauri::generate_context!())
        .expect("无法启动桌面窗口");
}
