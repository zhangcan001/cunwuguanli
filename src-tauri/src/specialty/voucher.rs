use super::{access, sql_error, Result};
use crate::DatabaseState;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(crate) struct Scope {
    from: String,
    to: String,
    category: String,
    voucher: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    id: String,
    category: String,
    summary: String,
    amount: String,
    attachments: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Voucher {
    date: String,
    direction: String,
    number: String,
    total: String,
    duplicate: bool,
    face_amount: Option<String>,
    /// 该凭证（同日期、方向、凭证号）全部有效分录的合计；无凭证号时为空
    entry_total: Option<String>,
    /// matched | mismatch | missing | none
    balance: &'static str,
    lines: Vec<Line>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeaderInput {
    number: String,
    date: String,
    direction: String,
    face_amount: String,
    remarks: Option<String>,
}

fn amount(cents: i128) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

pub(crate) fn parse_face(value: &str) -> Result<i64> {
    let value = value.trim();
    let error = "票面金额须为大于零的金额，最多 2 位小数。";
    let (whole, decimal) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || whole.len() > 10
        || decimal.len() > 2
        || !whole
            .bytes()
            .chain(decimal.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(error.into());
    }
    let whole = whole.parse::<i64>().map_err(|_| error)?;
    let fraction =
        decimal.parse::<i64>().unwrap_or(0) * 10_i64.pow((2 - decimal.len()) as u32);
    let cents = whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(fraction))
        .ok_or(error)?;
    if cents < 1 {
        return Err(error.into());
    }
    Ok(cents)
}

fn report(conn: &Connection, scope: &Scope) -> Result<Vec<Voucher>> {
    let from = crate::population::identity::date(&scope.from)?;
    let to = crate::population::identity::date(&scope.to)?;
    if !from.is_empty() && !to.is_empty() && from > to {
        return Err("起始日期不能晚于结束日期。".into());
    }
    let category = super::population_trim(&scope.category)?;
    let voucher = super::population_trim(&scope.voucher)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.id,r.record_date,r.direction,trim(coalesce(r.voucher_no,'')),r.category,r.summary,r.amount_cents,
         (SELECT count(*) FROM attachments a WHERE a.owner_type='collective_fund_records' AND a.owner_id=r.id AND a.deleted_at IS NULL)
         FROM collective_fund_records r WHERE r.deleted_at IS NULL AND (?1='' OR r.record_date>=?1)
         AND (?2='' OR r.record_date<=?2) AND (?3='' OR trim(r.category)=?3)
         AND (?4='' OR trim(r.voucher_no)=?4) ORDER BY r.record_date DESC,r.id LIMIT 10001",
        )
        .map_err(sql_error)?;
    let mut query = stmt
        .query(params![from, to, category, voucher])
        .map_err(sql_error)?;
    let mut groups = BTreeMap::<
        (String, String, String, String),
        (i128, bool, BTreeSet<(String, String, i64)>, Vec<Line>),
    >::new();
    let mut count = 0;
    while let Some(row) = query.next().map_err(sql_error)? {
        count += 1;
        if count > 10_000 {
            return Err("对账记录超过 10,000 条，请缩小日期或类别范围。".into());
        }
        let mut line = Line {
            id: row.get(0).map_err(sql_error)?,
            category: row.get(4).map_err(sql_error)?,
            summary: row.get(5).map_err(sql_error)?,
            amount: String::new(),
            attachments: row.get(7).map_err(sql_error)?,
        };
        let cents: i64 = row.get(6).map_err(sql_error)?;
        line.amount = amount(i128::from(cents));
        let number: String = row.get(3).map_err(sql_error)?;
        let key = (
            row.get(1).map_err(sql_error)?,
            row.get(2).map_err(sql_error)?,
            number.clone(),
            if number.is_empty() {
                line.id.clone()
            } else {
                String::new()
            },
        );
        let (total, duplicate, seen, lines) = groups.entry(key).or_default();
        *total += i128::from(cents);
        *duplicate |= !seen.insert((
            line.category.trim().into(),
            line.summary.trim().into(),
            cents,
        ));
        lines.push(line);
    }
    let mut faces = BTreeMap::<(String, String, String), i64>::new();
    if !groups.is_empty() {
        let mut stmt = conn
            .prepare(
                "SELECT trim(voucher_no),record_date,direction,face_amount_cents FROM collective_vouchers
             WHERE deleted_at IS NULL AND (?1='' OR record_date>=?1) AND (?2='' OR record_date<=?2)
               AND (?3='' OR trim(voucher_no)=?3)",
            )
            .map_err(sql_error)?;
        let mut rows = stmt
            .query(params![from, to, voucher])
            .map_err(sql_error)?;
        while let Some(row) = rows.next().map_err(sql_error)? {
            let number: String = row.get(0).map_err(sql_error)?;
            let date: String = row.get(1).map_err(sql_error)?;
            let direction: String = row.get(2).map_err(sql_error)?;
            let face: i64 = row.get(3).map_err(sql_error)?;
            faces.insert((number, date, direction), face);
        }
    }
    // 票面核对按凭证全部有效分录合计，不受类别筛选影响；分组键含具体日期，日期范围不会拆分同一凭证。
    let mut entries = BTreeMap::<(String, String, String), i128>::new();
    if !groups.is_empty() {
        let mut stmt = conn
            .prepare(
                "SELECT trim(voucher_no),record_date,direction,sum(amount_cents) FROM collective_fund_records
             WHERE deleted_at IS NULL AND trim(coalesce(voucher_no,''))<>''
               AND (?1='' OR record_date>=?1) AND (?2='' OR record_date<=?2)
               AND (?3='' OR trim(voucher_no)=?3)
             GROUP BY trim(voucher_no),record_date,direction",
            )
            .map_err(sql_error)?;
        let mut rows = stmt
            .query(params![from, to, voucher])
            .map_err(sql_error)?;
        while let Some(row) = rows.next().map_err(sql_error)? {
            entries.insert(
                (
                    row.get(0).map_err(sql_error)?,
                    row.get(1).map_err(sql_error)?,
                    row.get(2).map_err(sql_error)?,
                ),
                i128::from(row.get::<_, i64>(3).map_err(sql_error)?),
            );
        }
    }
    Ok(groups
        .into_iter()
        .rev()
        .map(
            |((date, direction, number, _), (sum, duplicate, _, lines))| {
                let header_key = (number.clone(), date.clone(), direction.clone());
                let face = (!number.is_empty())
                    .then(|| faces.get(&header_key).copied())
                    .flatten();
                let entry_total = (!number.is_empty())
                    .then(|| entries.get(&header_key).copied())
                    .flatten();
                let balance = if number.is_empty() {
                    "none"
                } else {
                    match (face, entry_total) {
                        (Some(face), Some(total)) if i128::from(face) == total => "matched",
                        (Some(_), _) => "mismatch",
                        (None, _) => "missing",
                    }
                };
                Voucher {
                    date,
                    direction,
                    number,
                    total: amount(sum),
                    duplicate,
                    face_amount: face.map(|cents| amount(i128::from(cents))),
                    entry_total: entry_total.map(amount),
                    balance,
                    lines,
                }
            },
        )
        .collect())
}

fn save_header(conn: &mut Connection, input: HeaderInput) -> Result<()> {
    let number = super::population_trim(&input.number)?;
    if number.is_empty() {
        return Err("请填写凭证号。无凭证号的明细不能登记票面金额。".into());
    }
    if number.chars().count() > 80 {
        return Err("凭证号过长。".into());
    }
    let date = crate::population::identity::date(&input.date)?;
    if date.is_empty() {
        return Err("请填写凭证日期。".into());
    }
    let direction = match input.direction.trim() {
        "income" | "收入" => "income",
        "expense" | "支出" => "expense",
        _ => return Err("收支方向无效。".into()),
    };
    let face = parse_face(&input.face_amount)?;
    let remarks = input
        .remarks
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            if value.chars().count() > 2000 {
                Err("备注过长。".to_owned())
            } else {
                Ok(value.to_owned())
            }
        })
        .transpose()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM collective_vouchers
         WHERE deleted_at IS NULL AND voucher_no=?1 AND record_date=?2 AND direction=?3",
            params![number, date, direction],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql_error)?;
    if let Some(id) = &existing {
        // 未提供备注时保留原备注。
        tx.execute(
            "UPDATE collective_vouchers SET face_amount_cents=?2,
             remarks=CASE WHEN ?4 THEN NULLIF(?3,'') ELSE remarks END,
             updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
            params![id, face, remarks, remarks.is_some()],
        )
        .map_err(sql_error)?;
    } else {
        tx.execute(
            "INSERT INTO collective_vouchers(id,voucher_no,record_date,direction,face_amount_cents,remarks)
             VALUES(?1,?2,?3,?4,?5,NULLIF(?6,''))",
            params![
                uuid::Uuid::new_v4().to_string(),
                number,
                date,
                direction,
                face,
                remarks
            ],
        )
        .map_err(sql_error)?;
    }
    crate::system::audit(
        &tx,
        "collective",
        if existing.is_some() {
            "voucher_update"
        } else {
            "voucher_create"
        },
        "success",
        Some(number),
    )?;
    tx.commit().map_err(sql_error)?;
    Ok(())
}

#[tauri::command]
pub(crate) fn specialty_voucher_reconcile(
    state: tauri::State<'_, DatabaseState>,
    filter: Scope,
) -> Result<Vec<Voucher>> {
    access(&state, |_, conn| report(conn, &filter))
}

#[tauri::command]
pub(crate) fn specialty_voucher_save(
    state: tauri::State<'_, DatabaseState>,
    input: HeaderInput,
) -> Result<()> {
    access(&state, |_, conn| save_header(conn, input))
}

#[tauri::command]
pub(crate) fn specialty_voucher_export(
    state: tauri::State<'_, DatabaseState>,
    filter: Scope,
) -> Result<String> {
    access(&state, |_, conn| {
        let rows = export_rows(report(conn, &filter)?);
        super::transfer::workbook(
            "凭证明细核对",
            &[
                "发生日期",
                "收支方向",
                "凭证号",
                "票面金额（元）",
                "分录小计（元）",
                "凭证分录合计（元）",
                "票面核对",
                "明细记录编号",
                "类别",
                "摘要",
                "明细金额（元）",
                "附件件数",
                "重复核对",
            ],
            &[3, 4, 5, 10],
            rows,
        )
    })
}

/// One row per book entry. Do not repeat group totals on every row,
/// which would let spreadsheets sum a split voucher more than once.
fn export_rows(data: Vec<Voucher>) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for group in data {
        let balance = match group.balance {
            "matched" => "票面相符",
            "mismatch" => "票面与凭证分录合计不符",
            "missing" => "尚未登记票面金额",
            _ => "无凭证号",
        };
        for (index, line) in group.lines.into_iter().enumerate() {
            let first = index == 0;
            rows.push(vec![
                group.date.clone(),
                if group.direction == "income" {
                    "收入".into()
                } else {
                    "支出".into()
                },
                group.number.clone(),
                if first {
                    group.face_amount.clone().unwrap_or_default()
                } else {
                    String::new()
                },
                if first { group.total.clone() } else { String::new() },
                if first {
                    group.entry_total.clone().unwrap_or_default()
                } else {
                    String::new()
                },
                if first { balance.into() } else { String::new() },
                line.id,
                line.category,
                line.summary,
                line.amount,
                line.attachments.to_string(),
                if group.duplicate {
                    "存在相同明细，请核对".into()
                } else {
                    String::new()
                },
            ]);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p11_voucher_groups_legal_splits_but_flags_duplicate_lines_without_double_counting() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(d.path()).unwrap();
        let mut db = store.connection.lock().unwrap();
        for (day, direction, category, title, cents) in [
            ("2026-03-01", "income", "租金", "分录一", 10001),
            ("2026-03-01", "income", "租金", "分录二", 20002),
            ("2026-03-01", "income", "租金", "分录二", 20002),
            ("2026-03-02", "expense", "维修", "单笔", 675),
        ] {
            db.execute("INSERT INTO collective_fund_records(id,record_date,direction,category,summary,voucher_no,amount_cents)
            VALUES(?1,?2,?3,?4,?5,'0001',?6)",params![uuid::Uuid::new_v4().to_string(),day,direction,category,title,cents]).unwrap();
        }
        let rows = report(
            &db,
            &Scope {
                from: "2026-03-01".into(),
                to: "2026-03-01".into(),
                category: "租金".into(),
                voucher: "0001".into(),
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].lines.len(), 3);
        assert_eq!(rows[0].total, "500.05");
        assert!(rows[0].duplicate);
        assert_eq!(rows[0].balance, "missing");
        assert!(rows[0].face_amount.is_none());

        save_header(
            &mut db,
            HeaderInput {
                number: "0001".into(),
                date: "2026-03-01".into(),
                direction: "income".into(),
                face_amount: "500.05".into(),
                remarks: None,
            },
        )
        .unwrap();
        let rows = report(
            &db,
            &Scope {
                from: "2026-03-01".into(),
                to: "2026-03-01".into(),
                category: "租金".into(),
                voucher: "0001".into(),
            },
        )
        .unwrap();
        assert_eq!(rows[0].face_amount.as_deref(), Some("500.05"));
        assert_eq!(rows[0].balance, "matched");

        save_header(
            &mut db,
            HeaderInput {
                number: "0001".into(),
                date: "2026-03-01".into(),
                direction: "income".into(),
                face_amount: "400.00".into(),
                remarks: Some("票面更正".into()),
            },
        )
        .unwrap();
        let rows = report(
            &db,
            &Scope {
                from: "2026-03-01".into(),
                to: "2026-03-01".into(),
                category: "租金".into(),
                voucher: "0001".into(),
            },
        )
        .unwrap();
        assert_eq!(rows[0].face_amount.as_deref(), Some("400.00"));
        assert_eq!(rows[0].balance, "mismatch");
    }

    fn insert_line(
        db: &Connection,
        day: &str,
        direction: &str,
        category: &str,
        title: &str,
        number: &str,
        cents: i64,
    ) {
        db.execute(
            "INSERT INTO collective_fund_records(id,record_date,direction,category,summary,voucher_no,amount_cents)
            VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![uuid::Uuid::new_v4().to_string(), day, direction, category, title, number, cents],
        )
        .unwrap();
    }

    fn scope(category: &str) -> Scope {
        Scope {
            from: "2026-04-01".into(),
            to: "2026-04-01".into(),
            category: category.into(),
            voucher: "".into(),
        }
    }

    fn header(face: &str, remarks: Option<&str>) -> HeaderInput {
        HeaderInput {
            number: "0007".into(),
            date: "2026-04-01".into(),
            direction: "income".into(),
            face_amount: face.into(),
            remarks: remarks.map(str::to_owned),
        }
    }

    #[test]
    fn voucher_category_filter_keeps_balance_against_full_entry_total() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(d.path()).unwrap();
        let mut db = store.connection.lock().unwrap();
        insert_line(&db, "2026-04-01", "income", "租金", "租金分录", "0007", 30000);
        insert_line(&db, "2026-04-01", "income", "承包费", "承包费分录", "0007", 20000);
        // 已删除的分录不计入凭证分录合计。
        insert_line(&db, "2026-04-01", "income", "租金", "已删除", "0007", 99999);
        db.execute(
            "UPDATE collective_fund_records SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE summary='已删除'",
            [],
        )
        .unwrap();
        save_header(&mut db, header("500.00", Some("原备注"))).unwrap();

        let all = report(&db, &scope("")).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].total, "500.00");
        assert_eq!(all[0].entry_total.as_deref(), Some("500.00"));
        assert_eq!(all[0].balance, "matched");

        let filtered = report(&db, &scope("租金")).unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].lines.len(), 1);
        assert_eq!(filtered[0].total, "300.00");
        assert_eq!(filtered[0].entry_total.as_deref(), Some("500.00"));
        assert_eq!(filtered[0].balance, "matched");

        // 界面不传备注时，更新票面金额不清除已有备注。
        save_header(&mut db, header("500.00", None)).unwrap();
        let remarks: Option<String> = db
            .query_row("SELECT remarks FROM collective_vouchers WHERE voucher_no='0007'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remarks.as_deref(), Some("原备注"));

        save_header(&mut db, header("450.00", None)).unwrap();
        let filtered = report(&db, &scope("租金")).unwrap();
        assert_eq!(filtered[0].balance, "mismatch");
    }

    #[test]
    fn voucher_export_writes_group_amounts_only_on_first_line() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(d.path()).unwrap();
        let mut db = store.connection.lock().unwrap();
        insert_line(&db, "2026-04-01", "income", "租金", "租金分录", "0007", 30000);
        insert_line(&db, "2026-04-01", "income", "承包费", "承包费分录", "0007", 20000);
        save_header(&mut db, header("500.00", None)).unwrap();

        let rows = export_rows(report(&db, &scope("")).unwrap());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][3], "500.00");
        assert_eq!(rows[0][4], "500.00");
        assert_eq!(rows[0][5], "500.00");
        assert_eq!(rows[0][6], "票面相符");
        assert_eq!(rows[1][3..7], [String::new(), String::new(), String::new(), String::new()]);
        // 明细金额逐行保留。
        let mut details: Vec<&str> = rows.iter().map(|row| row[10].as_str()).collect();
        details.sort();
        assert_eq!(details, ["200.00", "300.00"]);

        let rows = export_rows(report(&db, &scope("租金")).unwrap());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][4], "300.00");
        assert_eq!(rows[0][5], "500.00");
        assert_eq!(rows[0][6], "票面相符");
    }
}
