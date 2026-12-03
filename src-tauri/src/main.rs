#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod database;
#[cfg(test)]
mod database_tests;
mod office;
mod population;
mod security;
mod specialty;
mod spreadsheet;
mod storage;
mod system;

use serde::Serialize;
use tauri::{Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageStatus {
    cipher_version: String,
    schema_version: i64,
}

type DatabaseState = Result<storage::LocalStorage, ()>;
type RecoveryState = Option<storage::StorageSession>;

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
            let session = storage::StorageSession::acquire(&path).ok();
            let store = session
                .as_ref()
                .and_then(|session| session.load().ok())
                .ok_or(());
            app.manage(session);
            app.manage(store);
            system::start(app.handle().clone());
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
            population::files::archive_project_file_void,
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
            specialty::specialty_restore,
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
            specialty::transfer::specialty_template,
            office::office_subjects,
            office::archives::office_archive_list,
            office::archives::office_archive_read,
            office::archives::office_validate_word,
            office::documents::office_document_sources,
            office::documents::office_templates,
            office::documents::office_template_save,
            office::documents::office_document_prepare,
            office::documents::office_document_archive,
            office::documents::office_documents,
            office::ledger::office_ledger_template_save,
            office::ledger::office_ledger_templates,
            office::ledger::office_ledger_record_save,
            office::ledger::office_ledger_records,
            office::ledger::office_ledger_archive,
            office::ledger::office_ledger_export,
            office::ledger::office_ledger_statistics,
            office::print::office_pdf,
            office::print::office_print_preferences,
            office::print::office_print_jobs,
            office::print::office_print_start,
            office::print::office_print_finish,
            office::statistics::office_reports,
            office::statistics::office_statistics,
            office::statistics::office_statistics_export,
            system::configuration::system_settings,
            system::configuration::system_settings_save,
            system::configuration::system_backup_schedule,
            system::dashboard::system_dashboard,
            system::dashboard::system_appearance,
            system::dashboard::system_search,
            system::dashboard::system_reminders,
            system::dashboard::system_reminder_add,
            system::dashboard::system_reminder_finish,
            system::backup::system_backups,
            system::backup::system_backup_now,
            system::backup::system_backup_file,
            system::backup::system_backup_availability,
            system::backup::system_backup_export,
            system::backup::system_restart,
            system::audit::system_history,
            system::audit::system_history_options,
            system::audit::system_history_export
        ])
        .run(tauri::generate_context!())
        .expect("无法启动桌面窗口");
}
