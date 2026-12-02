#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod database;
#[cfg(test)]
mod database_tests;
mod population;
mod security;
mod specialty;
mod spreadsheet;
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
        .manage(spreadsheet::SpreadsheetJobs::default())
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
        .invoke_handler(tauri::generate_handler![
            storage_status,
            population::archive_list,
            population::residents::resident_detail,
            population::residents::resident_save,
            population::households::household_detail,
            population::households::household_save,
            population::households::family_change,
            population::files::archive_file_list,
            population::files::archive_file,
            population::files::archive_file_read,
            spreadsheet::spreadsheet_fields,
            spreadsheet::spreadsheet_inspect,
            spreadsheet::spreadsheet_headers,
            spreadsheet::spreadsheet_preview,
            spreadsheet::spreadsheet_cancel,
            spreadsheet::spreadsheet_commit,
            spreadsheet::spreadsheet_batches,
            spreadsheet::spreadsheet_undo,
            spreadsheet::spreadsheet_templates,
            spreadsheet::spreadsheet_save_template,
            spreadsheet::spreadsheet_export,
            specialty::specialty_tabs,
            specialty::specialty_list,
            specialty::specialty_detail,
            specialty::specialty_options,
            specialty::specialty_save,
            specialty::specialty_archive,
            specialty::specialty_categories,
            specialty::specialty_category_save,
            specialty::specialty_print_preview,
            specialty::transfer::specialty_export,
            specialty::transfer::specialty_import_batches,
            specialty::transfer::specialty_import_commit,
            specialty::transfer::specialty_import_preview,
            specialty::transfer::specialty_import_sheets,
            specialty::transfer::specialty_import_undo,
            specialty::transfer::specialty_template
        ])
        .run(tauri::generate_context!())
        .expect("无法启动桌面窗口");
}
