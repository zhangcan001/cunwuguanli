pub(crate) mod audit;
pub(crate) mod backup;
pub(crate) mod configuration;
pub(crate) mod dashboard;

use crate::population::{access, Result};
use crate::DatabaseState;
use rusqlite::{params, Connection};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";
const QUERY_ERROR: &str = "无法访问本机系统管理数据。";

fn db(_: rusqlite::Error) -> String {
    QUERY_ERROR.into()
}

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn text(value: &str, max: usize) -> Result<String> {
    let value = value.trim();
    if value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(format!("请检查输入长度（最多 {max} 字）及无效字符。"));
    }
    Ok(value.into())
}

pub(crate) fn audit(
    conn: &Connection,
    module: &str,
    action: &str,
    outcome: &str,
    summary: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO operation_logs(id,module,action,outcome,summary_code) VALUES(?1,?2,?3,?4,?5)",
        params![id(), module, action, outcome, summary],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn start(app: AppHandle) {
    {
        let state = app.state::<DatabaseState>();
        let _ = access(&state, |store, conn| {
            backup::cleanup(&store.root);
            backup::reconcile_interrupted(conn)?;
            audit(conn, "system", "startup", "success", None)
        });
    }
    std::thread::spawn(move || {
        loop {
            // Run independently of the visible route. Catch up after app startup.
            std::thread::sleep(std::time::Duration::from_secs(30));
            backup::automatic(&app);
        }
    });
}
