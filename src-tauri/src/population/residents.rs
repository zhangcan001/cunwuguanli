use super::{
    access, bounded, local_date, required, sql_error, ArchiveRow, ListOptions, PopulationKeys,
    Result,
};
use crate::{security, DatabaseState};
use hmac::{Hmac, Mac};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;
use zeroize::Zeroizing;

const AGE: &str = "CAST(strftime('%Y','now','localtime') AS INTEGER)-CAST(substr(r.birth_date,1,4) AS INTEGER)-(strftime('%m-%d','now','localtime')<substr(r.birth_date,6,5))";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResidentInput {
    pub name: String,
    pub gender: String,
    pub birth_date: String,
    pub status: String,
    pub registered_address: String,
    pub current_address: String,
    pub hukou_type: String,
    pub hukou_status: String,
    pub residence_status: String,
    pub education_level: String,
    pub occupation: String,
    pub remarks: String,
    pub id_number: Option<String>,
    pub phone: Option<String>,
    pub event_type: Option<String>,
    pub event_date: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PartyBadge {
    Confirmed,
    Listed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResidentDetail {
    number: String,
    name: String,
    status: String,
    gender: String,
    birth_date: String,
    registered_address: String,
    current_address: String,
    hukou_type: String,
    hukou_status: String,
    residence_status: String,
    education_level: String,
    occupation: String,
    remarks: String,
    id_mask: Option<String>,
    phone_mask: Option<String>,
    history: Vec<(String, String, String, String)>,
    memberships: Vec<(String, String, String, String, Option<String>)>,
    identity_review: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    card_identity: Option<String>,
    party_badge: Option<PartyBadge>,
}

pub(crate) fn normalized_id(input: &str) -> Option<String> {
    let value = input.trim().to_ascii_uppercase();
    let bytes = value.as_bytes();
    if bytes.len() == 18
        && bytes[..17].iter().all(u8::is_ascii_digit)
        && (bytes[17].is_ascii_digit() || bytes[17] == b'X')
    {
        Some(value)
    } else {
        None
    }
}

pub(crate) fn fingerprint(keys: &PopulationKeys, field: &str, value: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(keys.fingerprints.as_ref()).expect("fixed HMAC key");
    mac.update(field.as_bytes());
    mac.update(&[0]);
    mac.update(value.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn aad(id: &str, field: &str) -> String {
    format!("resident/v1/{id}/{field}")
}

fn stored_identity(
    conn: &Connection,
    keys: &PopulationKeys,
    id: &str,
) -> Result<Option<Zeroizing<String>>> {
    let sealed: Option<Vec<u8>> = conn
        .query_row(
            "SELECT id_number_enc FROM residents WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .map_err(sql_error)?;
    sealed
        .map(|bytes| {
            let clear = security::unseal(&keys.fields, &bytes, aad(id, "id").as_bytes())
                .map_err(|_| "原档案身份证无法通过校验。")?;
            Ok(Zeroizing::new(
                std::str::from_utf8(&clear)
                    .map_err(|_| "原档案身份证无法读取。")?
                    .to_owned(),
            ))
        })
        .transpose()
}

fn masked(keys: &PopulationKeys, id: &str, field: &str, value: Option<Vec<u8>>) -> Option<String> {
    let data = value?;
    let clear = security::unseal(&keys.fields, &data, aad(id, field).as_bytes()).ok();
    let suffix = clear
        .as_deref()
        .and_then(|b| std::str::from_utf8(b).ok())
        .filter(|s| s.is_ascii())
        .map(|s| &s[s.len().saturating_sub(4)..]);
    Some(suffix.map_or_else(|| "••••".into(), |s| format!("•••• {s}")))
}

pub(super) fn list(
    conn: &Connection,
    keys: &PopulationKeys,
    q: &str,
    status: &str,
    offset: i64,
    options: &ListOptions,
) -> Result<Vec<ArchiveRow>> {
    let exact = normalized_id(q).map(|id| fingerprint(keys, "id", &id));
    let sql = format!("SELECT r.id,r.archive_no,r.name,r.resident_status,h.household_name,
        r.current_address,r.birth_date,{AGE},r.gender,r.residence_status,r.id_number_enc,r.phone_enc
        FROM residents r LEFT JOIN household_members m ON m.resident_id=r.id AND m.is_current=1 AND m.deleted_at IS NULL
        LEFT JOIN households h ON h.id=m.household_id
        WHERE r.deleted_at IS NULL AND (?2='' OR r.resident_status=?2)
        AND (CASE WHEN ?3 IS NOT NULL THEN r.id_number_hmac=?3 ELSE
        ?1='' OR instr(r.name,?1)>0 OR instr(r.archive_no,?1)>0 OR instr(h.household_name,?1)>0 OR EXISTS (SELECT 1 FROM resident_archive_aliases a WHERE a.alias=?1 AND a.resident_id=r.id) END)
        AND (?5 IS NULL OR {AGE}>=?5) AND (?6 IS NULL OR {AGE}<=?6)
        ORDER BY CASE WHEN ?7 THEN r.name END,r.archive_no,r.id LIMIT 26 OFFSET ?4");
    let mut stmt = conn.prepare(&sql).map_err(sql_error)?;
    let rows = stmt
        .query_map(
            params![
                q,
                status,
                exact,
                offset,
                options.age_min,
                options.age_max,
                options.by_name.unwrap_or(false)
            ],
            |r| {
                let id: String = r.get(0)?;
                Ok(ArchiveRow {
                    number: r.get(1)?,
                    name: r.get(2)?,
                    status: r.get(3)?,
                    secondary: r.get(4)?,
                    address: r.get(5)?,
                    birth_date: r.get(6)?,
                    age: r.get(7)?,
                    member_count: None,
                    gender: r.get(8)?,
                    residence_status: r.get(9)?,
                    id_mask: masked(keys, &id, "id", r.get(10)?),
                    phone_mask: masked(keys, &id, "phone", r.get(11)?),
                    id,
                })
            },
        )
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn sensitive(
    keys: &PopulationKeys,
    id: &str,
    field: &str,
    raw: &str,
) -> Result<(Option<Vec<u8>>, Option<String>)> {
    if raw.trim().is_empty() {
        return Ok((None, None));
    }
    let value = Zeroizing::new(if field == "id" {
        normalized_id(raw).ok_or("身份证须为 18 位号码，末位可为 X。")?
    } else {
        let number: String = bounded(raw, 32)?
            .chars()
            .filter(|&c| c != ' ' && c != '-')
            .collect();
        let digits = number.strip_prefix('+').unwrap_or(&number);
        if !(5..=20).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err("电话号码格式无效。".into());
        }
        number
    });
    let encrypted = security::seal(&keys.fields, value.as_bytes(), aad(id, field).as_bytes())
        .map_err(|_| "敏感字段无法加密。")?;
    Ok((Some(encrypted), Some(fingerprint(keys, field, &value))))
}

pub(super) fn save(
    conn: &mut Connection,
    keys: &PopulationKeys,
    id: Option<String>,
    input: ResidentInput,
) -> Result<String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let action = if id.is_some() { "update" } else { "create" };
    let id = save_in(&tx, keys, id, input, None)?;
    crate::system::audit(&tx, "residents", action, "success", None)?;
    tx.commit().map_err(sql_error)?;
    Ok(id)
}

pub(crate) fn save_in(
    tx: &Connection,
    keys: &PopulationKeys,
    id: Option<String>,
    input: ResidentInput,
    batch: Option<&str>,
) -> Result<String> {
    let name = required(&input.name, 100)?;
    let gender = required(&input.gender, 30)?;
    let status = required(&input.status, 30)?;
    let birth = bounded(&input.birth_date, 10)?;
    let address = bounded(&input.current_address, 300)?;
    let registered = bounded(&input.registered_address, 300)?;
    let remarks = bounded(&input.remarks, 2000)?;
    let options = [
        &input.hukou_type,
        &input.hukou_status,
        &input.residence_status,
        &input.education_level,
        &input.occupation,
    ];
    for field in options {
        bounded(field, 100)?;
    }
    let today = local_date(tx)?;
    if !birth.is_empty()
        && (birth.len() != 10
            || birth > today.as_str()
            || !tx
                .query_row("SELECT date(?1,'+0 days') IS ?1", [birth], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(sql_error)?)
    {
        return Err("出生日期无效或晚于今天。".into());
    }
    let is_new = id.is_none();
    let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let old = if is_new {
        None
    } else {
        Some(tx.query_row("SELECT resident_status,current_address,coalesce(birth_date,''),gender FROM residents WHERE id=?1 AND deleted_at IS NULL",
            [&id], |r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).map_err(sql_error)?)
    };
    let event = match old.as_ref().map(|v| v.0.as_str()) {
        None => match input.event_type.as_deref() {
            Some("birth") if birth.is_empty() => return Err("出生登记须填写出生日期。".into()),
            Some("birth") => "birth",
            Some("move_in") => "move_in",
            _ => "registration",
        },
        Some(before) if before != status => match status {
            "deceased" => "death",
            "moved_out" => "move_out",
            "active" if before == "moved_out" => "move_in",
            _ => "correction",
        },
        _ => "correction",
    };
    let event_date = if event == "birth" {
        birth
    } else {
        let specified = bounded(input.event_date.as_deref().unwrap_or_default(), 10)?;
        if specified.is_empty() {
            &today
        } else {
            if specified.len() != 10
                || specified > today.as_str()
                || (!birth.is_empty() && specified < birth)
                || !tx
                    .query_row("SELECT date(?1,'+0 days') IS ?1", [specified], |r| {
                        r.get::<_, bool>(0)
                    })
                    .map_err(sql_error)?
            {
                return Err("变动生效日期无效，不能早于出生日期或晚于今天。".into());
            }
            specified
        }
    };
    if old.as_ref().is_some_and(|(before, ..)| before != status) {
        let latest_change = tx
            .query_row(
                "SELECT max(event_date) FROM resident_events
             WHERE resident_id=?1 AND event_type IN ('move_in','move_out','death','correction')
               AND old_status IS NOT new_status",
                [&id],
                |row| row.get::<_, Option<String>>(0),
            )
            .map_err(sql_error)?;
        if latest_change
            .as_deref()
            .is_some_and(|date| event_date < date)
        {
            return Err("变动生效日期不能早于此人的最近一次人口状态变动。请核对历史记录。".into());
        }
    }
    if let Some(raw) = input.id_number.as_deref().filter(|v| !v.trim().is_empty()) {
        super::identity::check_profile(raw, birth, gender, &today)?;
    } else if input.id_number.is_none()
        && old.as_ref().is_some_and(|v| v.2 != birth || v.3 != gender)
    {
        if let Some(raw) = stored_identity(tx, keys, &id)? {
            super::identity::check_profile(&raw, birth, gender, &today)
                .map_err(|why| format!("历史证件或档案需人工复核。{why}"))?;
        }
    }
    let (id_enc, id_hmac) = input
        .id_number
        .as_deref()
        .map(|v| sensitive(keys, &id, "id", v))
        .transpose()?
        .unwrap_or_default();
    let (phone_enc, phone_hmac) = input
        .phone
        .as_deref()
        .map(|v| sensitive(keys, &id, "phone", v))
        .transpose()?
        .unwrap_or_default();
    let number = if is_new {
        super::archive_numbers::issue(tx)?
    } else {
        tx.query_row("SELECT archive_no FROM residents WHERE id=?1", [&id], |r| {
            r.get(0)
        })
        .map_err(sql_error)?
    };
    tx.execute("INSERT INTO residents(id,archive_no,name,gender,birth_date,resident_status,registered_address,current_address,
        hukou_type,hukou_status,residence_status,education_level,occupation,remarks,id_number_enc,id_number_hmac,phone_enc,phone_hmac)
        VALUES(?1,?2,?3,?4,NULLIF(?5,''),?6,NULLIF(?7,''),NULLIF(?8,''),NULLIF(?9,''),NULLIF(?10,''),NULLIF(?11,''),
        NULLIF(?12,''),NULLIF(?13,''),NULLIF(?14,''),?15,?16,?17,?18)
        ON CONFLICT(id) DO UPDATE SET name=excluded.name,gender=excluded.gender,
        birth_date=excluded.birth_date,resident_status=excluded.resident_status,registered_address=excluded.registered_address,
        current_address=excluded.current_address,hukou_type=excluded.hukou_type,hukou_status=excluded.hukou_status,
        residence_status=excluded.residence_status,education_level=excluded.education_level,occupation=excluded.occupation,
        remarks=excluded.remarks,id_number_enc=CASE WHEN ?19 THEN excluded.id_number_enc ELSE residents.id_number_enc END,
        id_number_hmac=CASE WHEN ?19 THEN excluded.id_number_hmac ELSE residents.id_number_hmac END,
        phone_enc=CASE WHEN ?20 THEN excluded.phone_enc ELSE residents.phone_enc END,
        phone_hmac=CASE WHEN ?20 THEN excluded.phone_hmac ELSE residents.phone_hmac END,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![id,number,name,gender,birth,status,registered,address,input.hukou_type.trim(),input.hukou_status.trim(),
            input.residence_status.trim(),input.education_level.trim(),input.occupation.trim(),remarks,id_enc,id_hmac,
            phone_enc,phone_hmac,input.id_number.is_some(),input.phone.is_some()]).map_err(sql_error)?;
    tx.execute("INSERT INTO resident_events(id,resident_id,event_type,event_date,old_status,new_status,old_address,new_address,source,source_import_batch_id)
        VALUES(?1,?2,?3,?4,?5,?6,?7,NULLIF(?8,''),CASE WHEN ?9 IS NULL THEN 'population' ELSE 'import' END,?9)",
        params![Uuid::new_v4().to_string(),id,event,event_date,old.as_ref().map(|v|&v.0),status,old.as_ref().and_then(|v|v.1.as_deref()),address,batch]).map_err(sql_error)?;
    Ok(id)
}

#[tauri::command]
pub fn resident_save(
    state: tauri::State<'_, DatabaseState>,
    id: Option<String>,
    input: ResidentInput,
) -> Result<String> {
    access(&state, |store, conn| {
        save(conn, &store.population_keys, id, input)
    })
}

fn party_badge(conn: &Connection, resident: &str) -> Result<Option<PartyBadge>> {
    let record = conn
        .query_row(
            "SELECT p.status, coalesce(b.module='party_roster_alignment' AND b.status='committed',0)
             FROM party_profiles p LEFT JOIN import_batches b ON b.id=p.source_import_batch_id
             WHERE p.resident_id=?1 AND p.deleted_at IS NULL",
            [resident],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    Ok(
        match record
            .as_ref()
            .map(|(status, listed)| (status.as_str(), *listed))
        {
            Some(("active" | "probation", _)) => Some(PartyBadge::Confirmed),
            // The roster confirms the name is listed, not formal membership or current organization status.
            Some(("inactive", true)) => Some(PartyBadge::Listed),
            _ => None,
        },
    )
}

#[tauri::command]
pub async fn resident_detail(
    app: tauri::AppHandle,
    id: String,
    show_card_identity: Option<bool>,
) -> Result<ResidentDetail> {
    super::access_background(app, move |store, conn| {
        let mut result = conn.query_row("SELECT archive_no,name,resident_status,gender,birth_date,registered_address,current_address,
            hukou_type,hukou_status,residence_status,education_level,occupation,remarks,id_number_enc,phone_enc
            FROM residents WHERE id=?1 AND deleted_at IS NULL",[&id],|r|{
            let field = |n|r.get::<_,Option<String>>(n).map(|v|v.unwrap_or_default());
            Ok(ResidentDetail {number:r.get(0)?,name:r.get(1)?,status:r.get(2)?,gender:r.get(3)?,birth_date:field(4)?,
                registered_address:field(5)?,current_address:field(6)?,hukou_type:field(7)?,hukou_status:field(8)?,
                residence_status:field(9)?,education_level:field(10)?,occupation:field(11)?,remarks:field(12)?,
                id_mask:masked(&store.population_keys,&id,"id",r.get(13)?),phone_mask:masked(&store.population_keys,&id,"phone",r.get(14)?),
                history:vec![],memberships:vec![],identity_review:false,card_identity:None,party_badge:None})
        }).map_err(sql_error)?;
        let mut stmt = conn.prepare("SELECT event_date,event_type,COALESCE(old_status,''),COALESCE(new_status,'')
            FROM resident_events WHERE resident_id=?1 ORDER BY event_date DESC,created_at DESC,rowid DESC").map_err(sql_error)?;
        result.history = stmt
            .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(sql_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql_error)?;
        let mut stmt = conn.prepare("SELECT h.id,h.household_name,m.relationship,m.start_date,m.end_date
            FROM household_members m JOIN households h ON h.id=m.household_id WHERE m.resident_id=?1 AND m.deleted_at IS NULL
            ORDER BY m.is_current DESC,m.start_date DESC,m.created_at DESC").map_err(sql_error)?;
        result.memberships = stmt
            .query_map([&id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql_error)?;
        result.party_badge = party_badge(conn, &id)?;
        let today = local_date(conn)?;
        result.identity_review = match stored_identity(conn, &store.population_keys, &id) {
            Ok(Some(raw)) => {
                let needs_review =
                    super::identity::check_profile(&raw, &result.birth_date, &result.gender, &today)
                        .is_err();
                // Ordinary detail consumers only get the masked value. The local
                // read-only card explicitly asks for the stored identity.
                if show_card_identity == Some(true) {
                    result.card_identity = Some(raw.to_string());
                }
                needs_review
            }
            Ok(None) => false,
            Err(_) => true,
        };
        Ok(result)
    }).await
}

#[cfg(test)]
mod badge_tests {
    use super::*;

    #[test]
    fn gold_badge_follows_linked_current_party_profile_and_roster_provenance() {
        let db = crate::database::schema_reference().unwrap();
        let resident = "00000000-0000-4000-8000-000000000001";
        let same_name = "00000000-0000-4000-8000-000000000002";
        let profile = "00000000-0000-4000-8000-000000000003";
        let batch = "00000000-0000-4000-8000-000000000004";
        db.execute(
            "INSERT INTO residents(id,archive_no,name) VALUES
            (?1,'LBC-0001','合成同名'),(?2,'LBC-0002','合成同名')",
            params![resident, same_name],
        )
        .unwrap();
        assert_eq!(party_badge(&db, resident).unwrap(), None);
        db.execute(
            "INSERT INTO party_profiles(id,resident_id,status) VALUES(?1,?2,'active')",
            params![profile, resident],
        )
        .unwrap();
        assert_eq!(party_badge(&db, same_name).unwrap(), None);
        for (status, expected) in [
            ("active", Some(PartyBadge::Confirmed)),
            ("probation", Some(PartyBadge::Confirmed)),
            ("inactive", None),
            ("transferred", None),
        ] {
            db.execute("UPDATE party_profiles SET status=?1", [status])
                .unwrap();
            assert_eq!(party_badge(&db, resident).unwrap(), expected);
        }
        db.execute("INSERT INTO import_batches(id,file_name,module,source_sha256,status,total_rows,finished_at)
            VALUES(?1,'synthetic-2025.doc','party_roster_alignment',?2,'committed',1,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![batch,"a".repeat(64)]).unwrap();
        db.execute(
            "UPDATE party_profiles SET status='inactive',source_import_batch_id=?1",
            [batch],
        )
        .unwrap();
        assert_eq!(
            party_badge(&db, resident).unwrap(),
            Some(PartyBadge::Listed)
        );
        db.execute("UPDATE import_batches SET module='other_import'", [])
            .unwrap();
        assert_eq!(party_badge(&db, resident).unwrap(), None);
        db.execute(
            "UPDATE party_profiles SET status='active',deleted_at='2026-12-09T00:00:00.000Z'",
            [],
        )
        .unwrap();
        assert_eq!(party_badge(&db, resident).unwrap(), None);
    }
}
