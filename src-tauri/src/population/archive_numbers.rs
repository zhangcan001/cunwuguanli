use super::{bounded, sql_error, Result};
use rusqlite::{params, Connection, OptionalExtension};

const LAST: i64 = 9999;
pub(crate) const EXHAUSTED: &str = "村民档案编号已用至 LBC-9999，无法继续新增。";

pub(crate) fn last_issued(conn: &Connection) -> Result<i64> {
    conn.query_row(
        "SELECT last_issued FROM resident_archive_sequence WHERE singleton=1",
        [],
        |row| row.get(0),
    )
    .map_err(sql_error)
}

pub(crate) fn code(serial: i64) -> Result<String> {
    if !(1..=LAST).contains(&serial) {
        return Err(EXHAUSTED.into());
    }
    Ok(format!("LBC-{serial:04}"))
}

// All writers hold an immediate transaction; preview uses a rolled-back savepoint.
pub(super) fn issue(conn: &Connection) -> Result<String> {
    conn.query_row(
        "UPDATE resident_archive_sequence SET last_issued=last_issued+1
        WHERE singleton=1 AND last_issued<9999 RETURNING last_issued",
        [],
        |row| row.get(0),
    )
    .optional()
    .map_err(sql_error)?
    .ok_or_else(|| EXHAUSTED.into())
    .and_then(code)
}

pub(crate) fn prepare_preview(conn: &Connection, serial: i64) -> Result<()> {
    code(serial)?;
    conn.execute(
        "UPDATE resident_archive_sequence SET last_issued=?1 WHERE singleton=1",
        [serial - 1],
    )
    .map_err(sql_error)?;
    Ok(())
}

pub(crate) fn resolve(conn: &Connection, number: &str) -> Result<Option<String>> {
    conn.prepare_cached(
        "SELECT id FROM residents WHERE archive_no=?1
         UNION ALL SELECT resident_id FROM resident_archive_aliases WHERE alias=?1 LIMIT 1",
    )
    .map_err(sql_error)?
    .query_row([number], |row| row.get(0))
    .optional()
    .map_err(sql_error)
}

pub(crate) fn add_source_alias(conn: &Connection, resident: &str, number: &str) -> Result<()> {
    let number = bounded(number, 64)?;
    if number.is_empty() {
        return Ok(());
    }
    if number
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("LBC-"))
    {
        return Err("这个 LBC 编号尚不存在；新增村民请留空，系统会自动编号。".into());
    }
    conn.execute(
        "INSERT INTO resident_archive_aliases(alias,resident_id) VALUES(?1,?2)",
        params![number, resident],
    )
    .map_err(sql_error)?;
    Ok(())
}
