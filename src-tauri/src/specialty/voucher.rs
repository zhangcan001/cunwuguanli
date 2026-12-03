use super::{access, sql_error, Result};
use crate::DatabaseState;
use rusqlite::{params, Connection};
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
pub(crate) struct Voucher {
    date: String,
    direction: String,
    number: String,
    total: String,
    duplicate: bool,
    lines: Vec<Line>,
}

fn amount(cents: i128) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

fn report(conn: &Connection, scope: &Scope) -> Result<Vec<Voucher>> {
    let from = crate::population::identity::date(&scope.from)?;
    let to = crate::population::identity::date(&scope.to)?;
    if !from.is_empty() && !to.is_empty() && from > to {
        return Err("起始日期不能晚于结束日期。".into());
    }
    let category = super::population_trim(&scope.category)?;
    let voucher = super::population_trim(&scope.voucher)?;
    let mut stmt=conn.prepare(
        "SELECT r.id,r.record_date,r.direction,trim(coalesce(r.voucher_no,'')),r.category,r.summary,r.amount_cents,
         (SELECT count(*) FROM attachments a WHERE a.owner_type='collective_fund_records' AND a.owner_id=r.id AND a.deleted_at IS NULL)
         FROM collective_fund_records r WHERE r.deleted_at IS NULL AND (?1='' OR r.record_date>=?1)
         AND (?2='' OR r.record_date<=?2) AND (?3='' OR trim(r.category)=?3)
         AND (?4='' OR trim(r.voucher_no)=?4) ORDER BY r.record_date DESC,r.id LIMIT 10001"
    ).map_err(sql_error)?;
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
    Ok(groups
        .into_iter()
        .rev()
        .map(
            |((date, direction, number, _), (sum, duplicate, _, lines))| Voucher {
                date,
                direction,
                number,
                total: amount(sum),
                duplicate,
                lines,
            },
        )
        .collect())
}

#[tauri::command]
pub(crate) fn specialty_voucher_reconcile(
    state: tauri::State<'_, DatabaseState>,
    filter: Scope,
) -> Result<Vec<Voucher>> {
    access(&state, |_, conn| report(conn, &filter))
}

#[tauri::command]
pub(crate) fn specialty_voucher_export(
    state: tauri::State<'_, DatabaseState>,
    filter: Scope,
) -> Result<String> {
    access(&state, |_, conn| {
        let data = report(conn, &filter)?;
        // One row per book entry. Do not repeat group totals on every row,
        // which would let spreadsheets sum a split voucher more than once.
        let lines = data.into_iter().flat_map(|group| {
            group.lines.into_iter().map(move |line| {
                vec![
                    group.date.clone(),
                    if group.direction == "income" {
                        "收入".into()
                    } else {
                        "支出".into()
                    },
                    group.number.clone(),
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
                ]
            })
        });
        super::transfer::workbook(
            "凭证明细核对",
            &[
                "发生日期",
                "收支方向",
                "凭证号",
                "明细记录编号",
                "类别",
                "摘要",
                "明细金额（元）",
                "附件件数",
                "重复核对",
            ],
            &[],
            lines,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p11_voucher_groups_legal_splits_but_flags_duplicate_lines_without_double_counting() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::storage::LocalStorage::initialize(d.path()).unwrap();
        let db = store.connection.lock().unwrap();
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
    }
}
