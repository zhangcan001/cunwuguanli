use super::*;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Settings {
    pub office: String,
    township: String,
    region: String,
    phone: String,
    address: String,
    pub animation: bool,
    pub low_performance: bool,
    pub paper: String,
    pub printer: String,
    pub automatic: bool,
    pub backup_time: String,
    pub retention: u16,
    pub pinned: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            office: String::new(),
            township: String::new(),
            region: String::new(),
            phone: String::new(),
            address: String::new(),
            animation: true,
            low_performance: false,
            paper: "A4".into(),
            printer: String::new(),
            automatic: true,
            backup_time: "02:00".into(),
            retention: 30,
            pinned: ["residents", "households", "spreadsheet", "documents"]
                .into_iter()
                .map(String::from)
                .collect(),
        }
    }
}

pub(crate) const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("residents", "新增村民", "/residents?mode=new"),
    ("households", "新增家庭", "/households?mode=new"),
    ("spreadsheet", "Excel 导入", "/spreadsheet"),
    ("documents", "证明文书", "/documents"),
    ("archives", "档案资料", "/archives"),
    ("backup", "本地备份", "/backup"),
    ("print", "打印中心", "/print"),
    ("ledgers", "自定义台账", "/ledgers"),
];

pub(crate) fn settings(conn: &Connection) -> Result<Settings> {
    let json: Option<String> = conn
        .query_row(
            "SELECT value_json FROM app_settings WHERE key='system'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(db)?;
    json.map(|value| serde_json::from_str(&value).map_err(|_| QUERY_ERROR.into()))
        .unwrap_or_else(|| Ok(Settings::default()))
}

pub(crate) fn write(conn: &Connection, mut values: Settings) -> Result<()> {
    values.office = text(&values.office, 100)?;
    values.township = text(&values.township, 100)?;
    values.address = text(&values.address, 200)?;
    values.region = text(&values.region, 12)?;
    values.phone = text(&values.phone, 30)?;
    values.printer = text(&values.printer, 150)?;
    if !values.region.bytes().all(|c| c.is_ascii_digit()) {
        return Err("行政区划代码须为数字。".into());
    }
    if !values
        .phone
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b' ' | b'+' | b'-' | b'(' | b')'))
    {
        return Err("请核对联系电话。".into());
    }
    let time = values.backup_time.as_bytes();
    if time.len() != 5
        || time[2] != b':'
        || !time
            .iter()
            .enumerate()
            .all(|(i, b)| i == 2 || b.is_ascii_digit())
        || time[..2] > b"23"[..]
        || time[3..] > b"59"[..]
        || !(1..=365).contains(&values.retention)
    {
        return Err("请输入有效的每日备份时间及保留数量（1 到 365）。".into());
    }
    if !matches!(values.paper.as_str(), "A4" | "A5" | "Letter") {
        return Err("打印纸张规格无效。".into());
    }
    let mut keys = std::collections::BTreeSet::new();
    if values.pinned.len() > SHORTCUTS.len()
        || !values
            .pinned
            .iter()
            .all(|key| SHORTCUTS.iter().any(|(code, _, _)| code == key) && keys.insert(key))
    {
        return Err("快捷操作选择无效。".into());
    }
    let json = serde_json::to_string(&values).map_err(|_| QUERY_ERROR.to_string())?;
    conn.execute(
        &format!(
            "INSERT INTO app_settings(id,key,value_json) VALUES(?1,'system',?2)
        ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json,updated_at={NOW}"
        ),
        params![id(), json],
    )
    .map_err(db)?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    settings: Settings,
    shortcuts: &'static [(&'static str, &'static str, &'static str)],
    data_directory: String,
    backup_directory: String,
    cipher_version: String,
    schema_version: i64,
    app_version: &'static str,
    temp_files: usize,
}

#[tauri::command]
pub(crate) async fn system_settings(app: AppHandle) -> Result<Status> {
    tauri::async_runtime::spawn_blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            let pending = std::fs::read_dir(store.root.join("temp"))
                .map_err(|_| QUERY_ERROR.to_string())?
                .count();
            Ok(Status {
                settings: settings(conn)?,
                shortcuts: SHORTCUTS,
                data_directory: store.data.to_string_lossy().into(),
                backup_directory: store.root.join("backups").to_string_lossy().into(),
                cipher_version: store.cipher_version.clone(),
                schema_version: crate::database::schema_version(conn).map_err(db)?,
                app_version: env!("CARGO_PKG_VERSION"),
                temp_files: pending,
            })
        })
    })
    .await
    .map_err(|_| QUERY_ERROR.to_string())?
}

#[tauri::command]
pub(crate) fn system_settings_save(
    state: tauri::State<'_, DatabaseState>,
    values: Settings,
) -> Result<()> {
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(db)?;
        write(&tx, values)?;
        audit(&tx, "system", "configure", "success", None)?;
        tx.commit().map_err(db)
    })
}

#[tauri::command]
pub(crate) fn system_backup_schedule(
    state: tauri::State<'_, DatabaseState>,
    automatic: bool,
    time: String,
    retention: u16,
) -> Result<()> {
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(db)?;
        let mut values = settings(&tx)?;
        values.automatic = automatic;
        values.backup_time = time;
        values.retention = retention;
        write(&tx, values)?;
        audit(&tx, "backup", "configure_schedule", "success", None)?;
        tx.commit().map_err(db)
    })
}
