use super::{sql_error, Result, Target};
use crate::security::{self, Secret};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

#[derive(Deserialize, Serialize)]
pub(crate) struct Snapshot {
    pub row: serde_json::Value,
    pub references: Option<String>,
}

impl Snapshot {
    pub fn text(&self, field: &str) -> &str {
        self.row[field].as_str().unwrap_or_default()
    }

    pub fn unchanged(&self, other: &Self) -> bool {
        self.row.as_object().is_some_and(|object| {
            object.iter().all(|(key, value)| {
                matches!(
                    key.as_str(),
                    "updated_at" | "source_import_batch_id" | "id_number_enc" | "phone_enc"
                ) || other.row[key] == *value
            })
        })
    }
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<(String, bool)>> {
    let mut stmt = conn
        .prepare("SELECT name,upper(type)='BLOB' FROM pragma_table_info(?1) ORDER BY cid")
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn record_expression(columns: &[(String, bool)]) -> String {
    let fields = columns
        .iter()
        .map(|(key, blob)| {
            let column = quote(key);
            let value = if *blob {
                format!("CASE WHEN {column} IS NOT NULL THEN hex({column}) END")
            } else {
                column
            };
            format!("'{}',{value}", key.replace('\'', "''"))
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("json_object({fields})")
}

pub(crate) struct Records {
    target: &'static str,
    fields: Vec<(String, bool)>,
    select_row: String,
}

impl Records {
    pub fn new(conn: &Connection, target: &'static str) -> Result<Self> {
        let fields = columns(conn, target)?;
        let select_row = format!(
            "SELECT {} FROM {} WHERE id=?1",
            record_expression(&fields),
            target
        );
        Ok(Self {
            target,
            fields,
            select_row,
        })
    }

    pub fn get(&self, conn: &Connection, id: &str) -> Result<Snapshot> {
        let text: String = conn
            .prepare_cached(&self.select_row)
            .map_err(sql_error)?
            .query_row([id], |r| r.get(0))
            .map_err(sql_error)?;
        let row = serde_json::from_str(&text).map_err(|_| "档案快照无法读取。")?;
        Ok(Snapshot {
            row,
            references: None,
        })
    }

    pub(crate) fn has_equal_business_row(
        &self,
        conn: &Connection,
        id: &str,
        sample: &Snapshot,
    ) -> Result<bool> {
        let conditions = self
            .fields
            .iter()
            .filter(|(field, blob)| {
                !blob
                    && !matches!(
                        field.as_str(),
                        "id" | "created_at"
                            | "updated_at"
                            | "deleted_at"
                            | "source_import_batch_id"
                    )
            })
            .map(|(field, _)| {
                format!(
                    "{} IS json_extract(?2,'$.{}')",
                    quote(field),
                    field.replace('\'', "''")
                )
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let args = zeroize::Zeroizing::new(
            serde_json::to_string(&sample.row).map_err(|_| "无法核对导入记录。")?,
        );
        conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {} WHERE id<>?1 AND deleted_at IS NULL AND {conditions})",self.target),
            params![id,args.as_str()],|r|r.get(0)).map_err(sql_error)
    }

    pub fn restore(
        &self,
        conn: &Connection,
        id: &str,
        before: &Snapshot,
        batch: &str,
    ) -> Result<()> {
        let mut assignments = Vec::new();
        for (field, blob) in &self.fields {
            if field == "id" || (self.target == "residents" && field == "archive_no") {
                continue;
            }
            let key = quote(field);
            let expression = if field == "updated_at" {
                NOW.to_string()
            } else {
                // Column names come from the versioned schema rather than the import file.
                let path = format!("json_extract(?2,'$.{}')", field.replace('\'', "''"));
                if *blob {
                    format!("unhex({path})")
                } else {
                    path
                }
            };
            assignments.push(format!("{key}={expression}"));
        }
        let json = serde_json::to_string(&before.row).map_err(|_| "无法还原档案快照。")?;
        if self.target == "residents" {
            conn.execute("INSERT INTO resident_events(id,resident_id,event_type,event_date,old_status,new_status,
                old_address,new_address,source,source_import_batch_id)
                SELECT ?1,id,'correction',date('now','localtime'),resident_status,json_extract(?3,'$.resident_status'),
                current_address,json_extract(?3,'$.current_address'),'import_undo',?4 FROM residents WHERE id=?2",
                params![super::id(),id,json,batch]).map_err(sql_error)?;
        }
        let sql = format!(
            "UPDATE {} SET {} WHERE id=?1",
            self.target,
            assignments.join(",")
        );
        conn.execute(&sql, params![id, json]).map_err(sql_error)?;
        Ok(())
    }

    pub fn remove_insert(&self, conn: &Connection, id: &str, batch: &str) -> Result<()> {
        if self.target == "residents" {
            conn.execute("DELETE FROM resident_events WHERE resident_id=?1 AND source_import_batch_id=?2 AND source='import'",
                params![id,batch]).map_err(sql_error)?;
        }
        let mut bind: Vec<&dyn rusqlite::ToSql> = vec![&id];
        let provenance = if self
            .fields
            .iter()
            .any(|(key, _)| key == "source_import_batch_id")
        {
            bind.push(&batch);
            " AND source_import_batch_id=?2"
        } else {
            // The authenticated, batch-bound snapshot and the verified current row identify a link.
            ""
        };
        let removed = conn
            .execute(
                &format!("DELETE FROM {} WHERE id=?1{provenance}", self.target),
                bind.as_slice(),
            )
            .map_err(sql_error)?;
        if removed != 1 {
            return Err("档案来源与批次不一致，整批未撤销。".into());
        }

        Ok(())
    }
}

pub(crate) struct References(Vec<String>);

impl References {
    pub fn new(conn: &Connection, target: &'static str) -> Result<Self> {
        // Discover the declared foreign keys so that newly added business modules also protect undo.
        let mut stmt = conn
            .prepare(
                "SELECT s.name, f.\"from\" FROM sqlite_schema s
            JOIN pragma_foreign_key_list(s.name) f
            WHERE s.type='table' AND f.\"table\"=?1 AND f.\"to\"='id'
            ORDER BY s.name,f.\"from\"",
            )
            .map_err(sql_error)?;
        let foreign = stmt
            .query_map([target], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(sql_error)?;
        let mut queries = Vec::new();
        for row in foreign {
            let (table, field) = row.map_err(sql_error)?;
            // Source aliases are not independent business references and follow the resident.
            if table == "resident_archive_aliases" {
                continue;
            }
            queries.push(format!(
                "SELECT {} FROM {} WHERE {}=?1 ORDER BY rowid",
                record_expression(&columns(conn, &table)?),
                quote(&table),
                quote(&field)
            ));
        }
        queries.push(format!(
            "SELECT {} FROM attachments WHERE owner_id=?1 AND owner_type='{}' ORDER BY rowid",
            record_expression(&columns(conn, "attachments")?),
            target
        ));
        if target == "household_members" {
            // Withdrawing an imported household head must not strand members added later.
            for (table, filter) in [
                (
                    "household_members",
                    "household_id=(SELECT household_id FROM household_members WHERE id=?1)",
                ),
                (
                    "households",
                    "id=(SELECT household_id FROM household_members WHERE id=?1)",
                ),
            ] {
                queries.push(format!(
                    "SELECT {} FROM {table} WHERE {filter} ORDER BY id",
                    record_expression(&columns(conn, table)?)
                ));
            }
        }
        if target == "party_profiles" {
            for table in ["party_fee_records", "party_activity_members"] {
                queries.push(format!(
                    "SELECT {} FROM {table} WHERE resident_id=
                    (SELECT resident_id FROM party_profiles WHERE id=?1) ORDER BY rowid",
                    record_expression(&columns(conn, table)?)
                ));
            }
        }
        Ok(Self(queries))
    }

    pub fn digest(&self, conn: &Connection, id: &str) -> Result<String> {
        let mut hash = Sha256::new();
        for sql in &self.0 {
            let mut rows = conn.prepare_cached(sql).map_err(sql_error)?;
            let records = rows
                .query_map([id], |row| row.get::<_, String>(0))
                .map_err(sql_error)?;
            hash.update([0]);
            for record in records {
                hash.update(record.map_err(sql_error)?.as_bytes());
                hash.update([0xff]);
            }
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}

pub(crate) fn write(
    conn: &Connection,
    key: &Secret,
    batch: &str,
    target: &'static str,
    sequence: usize,
    id: &str,
    before: Option<&Snapshot>,
    after: &Snapshot,
) -> Result<()> {
    let seal = |side, snapshot| {
        let clear = zeroize::Zeroizing::new(
            serde_json::to_vec(snapshot).map_err(|_| "无法保存档案快照。")?,
        );
        security::seal(key, &clear, aad(batch, target, id, side).as_bytes())
            .map_err(|_| "无法加密档案快照。".to_string())
    };
    let before_encrypted = before
        .map(|snapshot| seal("before", snapshot))
        .transpose()?;
    let after_encrypted = seal("after", after)?;
    conn.execute(
        "INSERT INTO import_batch_changes(id,batch_id,sequence_no,target_type,target_id,action,before_snapshot_enc,after_snapshot_enc)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![super::id(),batch,sequence as i64,target,id,
            if before.is_some() {"update"} else {"insert"},before_encrypted,after_encrypted],
    ).map_err(sql_error)?;
    Ok(())
}

fn aad(batch: &str, target: &str, id: &str, side: &str) -> String {
    format!("import/v1/{batch}/{}/{id}/{side}", target)
}

pub(crate) fn undo(conn: &mut Connection, key: &Secret, batch: &str) -> Result<()> {
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let (module, count): (String,i64) = tx.query_row(
        "SELECT module,inserted_rows+updated_rows FROM import_batches WHERE id=?1 AND status='committed'", [batch],
        |r| Ok((r.get(0)?,r.get(1)?)),
    ).optional().map_err(sql_error)?.ok_or("仅已提交批次可以撤销。")?;
    let has_retry: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM import_batch_issues i JOIN import_batches b ON b.id=i.resolved_by
         WHERE i.batch_id=?1 AND b.status='committed')", [batch], |r| r.get(0),
    ).map_err(sql_error)?;
    if has_retry {
        return Err("请先撤销关联的补录批次，再撤销原批次。".into());
    }
    let population = module.parse::<Target>().ok();
    let target = population
        .map(Target::table)
        .or_else(|| crate::specialty::table_key(&module))
        .ok_or("导入目标无效。")?;
    let family = matches!(population, Some(Target::HouseholdMembers));
    let changes = {
        let mut stmt = tx
            .prepare(
                "SELECT target_type,target_id,before_snapshot_enc,after_snapshot_enc
            FROM import_batch_changes WHERE batch_id=?1 ORDER BY sequence_no DESC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([batch], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<Vec<u8>>>(2)?,
                    r.get::<_, Vec<u8>>(3)?,
                ))
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?
    };
    if count <= 0 || (!family && count as usize != changes.len()) {
        return Err("批次的变更记录不完整，无法撤销。".into());
    }
    let allowed = if family {
        let expected = super::family::expected_changes(&tx, batch)?;
        let actual: std::collections::BTreeSet<_> = changes
            .iter()
            .map(|(kind, id, _, _)| (kind.clone(), id.clone()))
            .collect();
        if expected != actual
            || actual.len() != changes.len()
            || actual
                .iter()
                .filter(|(kind, _)| kind == "household_members")
                .count()
                != count as usize
        {
            return Err("家庭批次关联或变更记录不完整，无法撤销。".into());
        }
        super::family::undo_kinds().to_vec()
    } else if target == "collective_fund_records" {
        // Fund imports may also snapshot voucher headers for face-amount writes.
        if changes.iter().any(|(kind, _, _, _)| {
            kind != "collective_fund_records" && kind != "collective_vouchers"
        }) {
            return Err("批次的档案类型不一致，无法撤销。".into());
        }
        vec!["collective_fund_records", "collective_vouchers"]
    } else {
        vec![target]
    };
    let readers = allowed
        .into_iter()
        .map(|kind| {
            Ok((
                kind,
                (Records::new(&tx, kind)?, References::new(&tx, kind)?),
            ))
        })
        .collect::<Result<std::collections::BTreeMap<_, _>>>()?;
    let mut verified = Vec::new();
    for (module, id, before, after) in changes {
        let (kind, (records, refs)) = readers
            .get_key_value(module.as_str())
            .ok_or("批次的档案类型不一致，无法撤销。")?;
        if family && before.is_some() {
            return Err("家庭批次存在非新增的历史记录，无法自动撤销。".into());
        }
        let open = |side, envelope: &[u8]| -> Result<Snapshot> {
            let clear = security::unseal(key, envelope, aad(batch, kind, &id, side).as_bytes())
                .map_err(|_| "批次快照校验失败。")?;
            serde_json::from_slice(&clear).map_err(|_| "批次快照无法读取。".into())
        };
        let current = records
            .get(&tx, &id)
            .map_err(|_| "档案在导入后已变动，整批未撤销。")?;
        let mut expected = open("after", &after)?;
        if *kind == "residents"
            && current.text("archive_no") != expected.text("archive_no")
            && crate::population::archive_numbers::resolve(&tx, expected.text("archive_no"))?
                .as_deref()
                == Some(&id)
        {
            expected.row["archive_no"] = current.row["archive_no"].clone();
        }
        if current.row != expected.row
            || expected.references.as_deref() != Some(&refs.digest(&tx, &id)?)
        {
            return Err("档案或相关记录在导入后已变动，整批未撤销。".into());
        }
        let before = before
            .as_ref()
            .map(|value| open("before", value))
            .transpose()?;
        verified.push((*kind, id, before));
    }
    for (kind, id, before) in verified {
        let (records, _) = &readers[kind];
        if let Some(before) = before {
            records.restore(&tx, &id, &before, batch)?;
        } else {
            records.remove_insert(&tx, &id, batch)?;
        }
    }
    tx.execute(
        "UPDATE import_batches SET status='reverted',reverted_at=
        max(finished_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1",
        [batch],
    )
    .map_err(sql_error)?;
    if let Some(target) = population {
        super::audit(&tx, target, "import_undo", Some(batch))?;
    } else {
        crate::specialty::audit_import_undo(&tx, target, batch)?;
    }
    tx.commit().map_err(sql_error)
}
