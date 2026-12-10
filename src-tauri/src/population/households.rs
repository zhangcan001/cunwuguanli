use super::{access, bounded, local_date, required, sql_error, ArchiveRow, ListOptions, Result};
use crate::DatabaseState;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct HouseholdInput {
    pub(crate) number: String,
    pub(crate) name: String,
    pub(crate) address: String,
    pub(crate) remarks: String,
}

#[derive(Serialize)]
pub struct HouseholdDetail {
    number: String,
    name: String,
    address: String,
    remarks: String,
    status: String,
    members: Vec<Member>,
    history: Vec<(String, String, String, String)>,
    terms: Vec<(String, String, String, String, Option<String>)>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    id: String,
    resident_id: String,
    number: String,
    name: String,
    relationship: String,
    head: bool,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Adjust,
    HeadChange,
    Split,
    Merge,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub(super) resident_id: String,
    pub(super) relationship: String,
    pub(super) head: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FamilyChange {
    kind: Kind,
    source_id: String,
    target_id: Option<String>,
    new_household: Option<HouseholdInput>,
    expected_source: Vec<String>,
    expected_target: Vec<String>,
    source: Vec<Placement>,
    target: Vec<Placement>,
    remarks: String,
}

pub(super) fn list(
    conn: &Connection,
    q: &str,
    status: &str,
    offset: i64,
    options: &ListOptions,
) -> Result<Vec<ArchiveRow>> {
    let mut stmt=conn.prepare("SELECT h.id,h.household_no,h.household_name,h.household_status,h.address,
        (SELECT r.name FROM household_members m JOIN residents r ON r.id=m.resident_id
         WHERE m.household_id=h.id AND m.is_current=1 AND m.is_head=1 AND m.deleted_at IS NULL),
        (SELECT count(*) FROM household_members m WHERE m.household_id=h.id AND m.is_current=1 AND m.deleted_at IS NULL)
        FROM households h WHERE h.deleted_at IS NULL AND (?2='' OR h.household_status=?2)
        AND (?1='' OR instr(h.household_no,?1)>0 OR instr(h.household_name,?1)>0 OR instr(h.address,?1)>0
        OR EXISTS(SELECT 1 FROM household_members m JOIN residents r ON r.id=m.resident_id
        WHERE m.household_id=h.id AND m.is_current=1 AND m.deleted_at IS NULL AND instr(r.name,?1)>0))
        ORDER BY CASE WHEN ?4 THEN h.household_name END,h.household_no,h.id LIMIT 26 OFFSET ?3").map_err(sql_error)?;
    let rows = stmt
        .query_map(
            params![q, status, offset, options.by_name.unwrap_or(false)],
            |r| {
                Ok(ArchiveRow {
                    id: r.get(0)?,
                    number: r.get(1)?,
                    name: r.get(2)?,
                    status: r.get(3)?,
                    address: r.get(4)?,
                    secondary: r.get(5)?,
                    member_count: r.get(6)?,
                    age: None,
                    birth_date: None,
                    gender: None,
                    residence_status: None,
                    id_mask: None,
                    phone_mask: None,
                })
            },
        )
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn current(conn: &Connection, id: &str) -> Result<Vec<Member>> {
    let mut stmt=conn.prepare("SELECT m.id,m.resident_id,r.archive_no,r.name,m.relationship,m.is_head
        FROM household_members m JOIN residents r ON r.id=m.resident_id
        WHERE m.household_id=?1 AND m.is_current=1 AND m.deleted_at IS NULL ORDER BY m.is_head DESC,r.archive_no").map_err(sql_error)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(Member {
                id: r.get(0)?,
                resident_id: r.get(1)?,
                number: r.get(2)?,
                name: r.get(3)?,
                relationship: r.get(4)?,
                head: r.get(5)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn editable(conn: &Connection, id: &str) -> Result<()> {
    let state: String = conn
        .query_row(
            "SELECT household_status FROM households WHERE id=?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .map_err(sql_error)?;
    if state == "merged" {
        return Err("此家庭已并入其他家庭，只能查阅历史。".into());
    }
    Ok(())
}

pub(crate) fn save(conn: &Connection, id: Option<String>, input: HouseholdInput) -> Result<String> {
    let number = required(&input.number, 64)?;
    let name = required(&input.name, 100)?;
    let address = bounded(&input.address, 300)?;
    let remarks = bounded(&input.remarks, 2000)?;
    if let Some(id) = &id {
        editable(conn, id)?;
    }
    let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    conn.execute("INSERT INTO households(id,household_no,household_name,address,remarks)
        VALUES(?1,?2,?3,NULLIF(?4,''),NULLIF(?5,'')) ON CONFLICT(id) DO UPDATE SET
        household_no=excluded.household_no,household_name=excluded.household_name,address=excluded.address,
        remarks=excluded.remarks,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![id,number,name,address,remarks]).map_err(sql_error)?;
    Ok(id)
}

#[tauri::command]
pub fn household_save(
    state: tauri::State<'_, DatabaseState>,
    id: Option<String>,
    input: HouseholdInput,
) -> Result<String> {
    access(&state, |_, conn| {
        let tx = conn.transaction().map_err(sql_error)?;
        let action = if id.is_some() { "update" } else { "create" };
        let key = save(&tx, id, input)?;
        crate::system::audit(&tx, "households", action, "success", None)?;
        tx.commit().map_err(sql_error)?;
        Ok(key)
    })
}

#[tauri::command]
pub async fn household_detail(app: tauri::AppHandle, id: String) -> Result<HouseholdDetail> {
    super::access_background(app, move |_, conn| {
        let mut detail=conn.query_row("SELECT household_no,household_name,COALESCE(address,''),COALESCE(remarks,''),household_status
         FROM households WHERE id=?1 AND deleted_at IS NULL",[&id],|r|Ok(HouseholdDetail{
            number:r.get(0)?,name:r.get(1)?,address:r.get(2)?,remarks:r.get(3)?,status:r.get(4)?,
            members:vec![],history:vec![],terms:vec![],
        })).map_err(sql_error)?;
        detail.members = current(conn, &id)?;
        let mut stmt=conn.prepare("SELECT e.event_date,e.event_type,
         COALESCE(a.household_name,''),COALESCE(b.household_name,'')
         FROM household_events e LEFT JOIN households a ON a.id=e.old_household_id LEFT JOIN households b ON b.id=e.new_household_id
         WHERE e.old_household_id=?1 OR e.new_household_id=?1 ORDER BY e.event_date DESC,e.created_at DESC,e.rowid DESC").map_err(sql_error)?;
        detail.history = stmt
            .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(sql_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql_error)?;
        let mut stmt=conn.prepare("SELECT r.name,r.archive_no,m.relationship,m.start_date,m.end_date FROM household_members m
         JOIN residents r ON r.id=m.resident_id WHERE m.household_id=?1 AND m.deleted_at IS NULL
         ORDER BY m.is_current DESC,m.start_date DESC,m.created_at DESC").map_err(sql_error)?;
        detail.terms = stmt
            .query_map([&id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql_error)?;
        Ok(detail)
    }).await
}

fn check_set(rows: &[Placement]) -> Result<()> {
    if rows.len() > 500 {
        return Err("单个家庭最多可提交 500 名成员。".into());
    }
    if !rows.is_empty() && rows.iter().filter(|r| r.head).count() != 1 {
        return Err("有成员的家庭必须指定一名户主。".into());
    }
    for row in rows {
        let role = required(&row.relationship, 40)?;
        if row.head != (role == "head") {
            return Err("户主与成员的关系填写不一致。".into());
        }
    }
    Ok(())
}

fn expected(existing: &[Member], revisions: &[String]) -> bool {
    existing.len() == revisions.len()
        && existing.iter().map(|m| &m.id).collect::<BTreeSet<_>>() == revisions.iter().collect()
}

pub(super) fn change(conn: &mut Connection, data: FamilyChange) -> Result<String> {
    let remarks = bounded(&data.remarks, 2000)?;
    check_set(&data.source)?;
    check_set(&data.target)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    editable(&tx, &data.source_id)?;
    let old_source = current(&tx, &data.source_id)?;
    if !expected(&old_source, &data.expected_source) {
        return Err("成员已变动，请重新打开家庭详情。".into());
    }
    if data.target_id.as_ref() == Some(&data.source_id) {
        return Err("请选择另一个家庭。".into());
    }
    let mut old_target = vec![];
    let target = match (data.kind, data.target_id, data.new_household) {
        (Kind::Adjust | Kind::HeadChange, None, None)
            if data.target.is_empty() && data.expected_target.is_empty() =>
        {
            None
        }
        (Kind::Split, None, Some(new))
            if !data.target.is_empty()
                && !data.source.is_empty()
                && data.expected_target.is_empty() =>
        {
            Some(save(&tx, None, new)?)
        }
        (Kind::Merge, Some(id), None)
            if data.source.is_empty() && !data.target.is_empty() && !old_source.is_empty() =>
        {
            editable(&tx, &id)?;
            old_target = current(&tx, &id)?;
            if !expected(&old_target, &data.expected_target) {
                return Err("目标家庭已变动，请重新打开详情。".into());
            }
            Some(id)
        }
        _ => return Err("成员变更内容不完整。".into()),
    };
    let mut after = BTreeMap::new();
    for (house, placements) in [
        (Some(data.source_id.as_str()), data.source.as_slice()),
        (target.as_deref(), data.target.as_slice()),
    ] {
        for p in placements {
            if after
                .insert(
                    p.resident_id.as_str(),
                    (house.expect("validated target"), p),
                )
                .is_some()
            {
                return Err("同一成员只能保留在一个家庭。".into());
            }
        }
    }
    let before: BTreeMap<_, _> = old_source
        .iter()
        .map(|m| (m.resident_id.as_str(), (data.source_id.as_str(), m)))
        .chain(
            old_target
                .iter()
                .map(|m| (m.resident_id.as_str(), (target.as_deref().unwrap(), m))),
        )
        .collect();
    if data.kind != Kind::Adjust && !after.keys().eq(before.keys()) {
        return Err("分户、并户和变更户主必须保留全部原成员。".into());
    }
    if data.kind == Kind::HeadChange
        && old_source
            .iter()
            .find(|m| m.head)
            .map(|m| m.resident_id.as_str())
            == data
                .source
                .iter()
                .find(|m| m.head)
                .map(|m| m.resident_id.as_str())
    {
        return Err("请指定新的户主。".into());
    }
    let today = local_date(&tx)?;
    let changed: BTreeSet<_> = before
        .keys()
        .chain(after.keys())
        .copied()
        .filter(|r| match (before.get(r), after.get(r)) {
            (Some((a, m)), Some((b, p))) => {
                a != b || m.relationship != p.relationship.trim() || m.head != p.head
            }
            _ => true,
        })
        .collect();
    if changed.is_empty() {
        return Err("成员关系没有变化。".into());
    }
    for r in &changed {
        if let Some((_, m)) = before.get(r) {
            tx.execute("UPDATE household_members SET is_current=0,end_date=?1 WHERE id=?2 AND is_current=1",params![today,m.id]).map_err(sql_error)?;
        }
    }
    let category = match data.kind {
        Kind::Adjust => "adjust",
        Kind::HeadChange => "head_change",
        Kind::Split => "split",
        Kind::Merge => "merge",
    };
    let event = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO household_events(id,event_type,old_household_id,new_household_id,event_date,description)
         VALUES(?1,?2,?3,?4,?5,NULLIF(?6,''))",params![event,category,data.source_id,target.as_deref().unwrap_or(&data.source_id),today,remarks]).map_err(sql_error)?;
    for resident in changed {
        let new_id = if let Some((house, p)) = after.get(resident) {
            let available: Option<String> = tx
                .query_row(
                    "SELECT id FROM residents WHERE id=?1 AND deleted_at IS NULL",
                    [resident],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql_error)?;
            if available.is_none() {
                return Err("选中的村民已不可用。".into());
            }
            let term = Uuid::new_v4().to_string();
            tx.execute("INSERT INTO household_members(id,household_id,resident_id,relationship,is_head,start_date)
                VALUES(?1,?2,?3,?4,?5,?6)",params![term,house,resident,p.relationship.trim(),p.head,today]).map_err(sql_error)?;
            Some(term)
        } else {
            None
        };
        tx.execute("INSERT INTO household_event_members(id,event_id,resident_id,old_membership_id,new_membership_id)
            VALUES(?1,?2,?3,?4,?5)",params![Uuid::new_v4().to_string(),event,resident,before.get(resident).map(|(_,m)|&m.id),new_id]).map_err(sql_error)?;
    }
    if data.kind == Kind::Merge {
        tx.execute("UPDATE households SET household_status='merged',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",[&data.source_id]).map_err(sql_error)?;
    }
    for house in std::iter::once(data.source_id.as_str()).chain(target.as_deref()) {
        let valid = tx
            .query_row(
                "SELECT count(*)=0 OR sum(is_head)=1 FROM household_members
            WHERE household_id=?1 AND is_current=1 AND deleted_at IS NULL",
                [house],
                |r| r.get::<_, bool>(0),
            )
            .map_err(sql_error)?;
        if !valid {
            return Err("家庭关系缺少有效户主，变更已回滚。".into());
        }
    }
    crate::system::audit(&tx, "households", "change_membership", "success", None)?;
    tx.commit().map_err(sql_error)?;
    Ok(target.unwrap_or(data.source_id))
}

#[tauri::command]
pub fn family_change(state: tauri::State<'_, DatabaseState>, data: FamilyChange) -> Result<String> {
    access(&state, |_, conn| change(conn, data))
}
