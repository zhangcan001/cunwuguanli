use super::*;

const ENTITY: &str = "household_members";
const KINDS: [&str; 4] = [
    "households",
    ENTITY,
    "household_events",
    "household_event_members",
];

#[derive(Serialize)]
struct Home {
    id: String,
    name: String,
    address: String,
    revision: String,
    head: Option<(String, String)>,
}

#[derive(Serialize)]
struct Member {
    row: usize,
    id: String,
    name: String,
    role: &'static str,
    term: Option<String>,
    family_name: String,
    address: String,
    head_name: String,
}

#[derive(Serialize)]
struct Group {
    number: String,
    home: Option<Home>,
    members: Vec<Member>,
    name: String,
    address: String,
}

fn home(conn: &Connection, number: &str) -> Result<Option<Home>> {
    let found = conn
        .query_row(
            "SELECT id,household_name,coalesce(address,''),updated_at,
         household_status='active' AND deleted_at IS NULL FROM households WHERE household_no=?1",
            [number],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()
        .map_err(sql_error)?;
    let Some((id, name, address, revision, active)): Option<(
        String,
        String,
        String,
        String,
        bool,
    )> = found
    else {
        return Ok(None);
    };
    if !active {
        return Err("家庭档案已归档或并户，请人工核对。".into());
    }
    let head = conn
        .query_row(
            "SELECT r.id,r.name FROM household_members m JOIN residents r ON r.id=m.resident_id
         WHERE m.household_id=?1 AND m.is_current=1 AND m.deleted_at IS NULL AND m.is_head=1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    Ok(Some(Home {
        id,
        name,
        address,
        revision,
        head,
    }))
}

fn roles(value: &str) -> Result<&'static str> {
    Ok(match value {
        "head" | "户主" | "本人" => "head",
        "spouse" | "配偶" | "丈夫" | "妻子" => "spouse",
        "child" | "子女" | "儿子" | "女儿" => "child",
        "parent" | "父母" | "父亲" | "母亲" => "parent",
        "sibling" | "兄弟姐妹" | "哥哥" | "弟弟" | "姐姐" | "妹妹" => "sibling",
        "other" | "其他" | "其它" => "other",
        _ => return Err("与户主关系无效，请填写户主、配偶、子女、父母、兄弟姐妹或其他。".into()),
    })
}

fn resolve_identity(
    conn: &Connection,
    keys: &PopulationKeys,
    archive: &str,
    clear: &str,
) -> Result<String> {
    if archive.is_empty() && clear.is_empty() {
        return Err("必须填写现有个人档案编号或通过核验的身份证，不按姓名匹配。".into());
    }
    let book = if archive.is_empty() {
        None
    } else {
        Some(
            lookup(conn, Target::Residents, "archive_no", archive)?
                .ok_or("个人档案编号不存在，请先导入村民档案。")?,
        )
    };
    let card = if clear.is_empty() {
        None
    } else {
        let (validated, _, _) = validation::id_info(clear)?;
        Some(
            lookup(
                conn,
                Target::Residents,
                "id_number_hmac",
                &residents::fingerprint(keys, "id", &validated),
            )?
            .ok_or("身份证未关联已有村民档案，请人工核对。")?,
        )
    };
    if book.is_some() && card.is_some() && book != card {
        return Err("档案编号和身份证指向不同村民，请人工核对。".into());
    }
    book.or(card).ok_or_else(|| "无法可靠识别村民。".into())
}

fn member(
    conn: &Connection,
    keys: &PopulationKeys,
    number: &str,
    values: &Values<'_>,
    row: usize,
    today: &str,
) -> Result<Member> {
    let get = |key| values.get(key).copied().unwrap_or("");
    let id = resolve_identity(conn, keys, get("archive_no"), get("id_number"))?;
    let name: String = conn.query_row("SELECT name FROM residents WHERE id=?1 AND deleted_at IS NULL AND resident_status='active'",
        [&id], |r| r.get(0)).optional().map_err(sql_error)?.ok_or("村民已不在册，不自动建立家庭关系。")?;
    if !get("name").is_empty() && get("name") != name {
        return Err("提供的姓名与该编号对应档案不一致。".into());
    }
    let role = roles(get("relationship"))?;
    if !get("head_flag").is_empty() {
        match (get("head_flag"), role == "head") {
            ("是" | "1" | "yes" | "true", true) | ("否" | "0" | "no" | "false", false) => {}
            _ => return Err("是否户主与成员关系不一致。".into()),
        }
    }
    let current: Option<(String,String,String)> = conn.query_row(
        "SELECT m.id,h.household_no,m.relationship FROM household_members m JOIN households h ON h.id=m.household_id
         WHERE m.resident_id=?1 AND m.is_current=1 AND m.deleted_at IS NULL",
        [&id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))
    ).optional().map_err(sql_error)?;
    let term = match current {
        Some((term, family, old)) if family == number && old == role => Some(term),
        Some(_) => {
            return Err("村民已有其他家庭或成员关系不同，请用分户、并户或成员调整流程。".into())
        }
        None => {
            let future: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM household_members WHERE resident_id=?1 AND deleted_at IS NULL AND end_date>?2)",
                params![id,today], |r| r.get(0)).map_err(sql_error)?;
            if future {
                return Err("成员关系与原有历史有效期冲突。".into());
            }
            None
        }
    };
    let family_name = get("household_name");
    let address = get("address");
    let head_name = get("head_name");
    if family_name.chars().count() > 100
        || address.chars().count() > 500
        || head_name.chars().count() > 100
        || [family_name, address, head_name]
            .iter()
            .any(|text| text.chars().any(char::is_control))
    {
        return Err("家庭名称、地址或户主姓名格式不合规。".into());
    }
    Ok(Member {
        row,
        id,
        name,
        role,
        term,
        family_name: family_name.into(),
        address: address.into(),
        head_name: head_name.into(),
    })
}

fn group(conn: &Connection, number: &str, members: Vec<Member>) -> Result<Group> {
    if members.len() > 500 {
        return Err("一个家庭每次最多导入 500 名成员。".into());
    }
    let home = home(conn, number)?;
    let heads: Vec<_> = members.iter().filter(|m| m.role == "head").collect();
    if heads.len() > 1 {
        return Err("同一家庭有多行户主。".into());
    }
    let known_head = home.as_ref().and_then(|h| h.head.as_ref());
    let head_name = match (known_head, heads.first()) {
        (Some((id, name)), Some(head)) if head.id != *id => {
            return Err("家庭已有另一位户主，请使用变更户主流程。".into())
        }
        (Some((_, name)), _) => name,
        (None, Some(head)) => &head.name,
        _ => return Err("家庭尚无户主，本组必须包含一名户主。".into()),
    };
    if members
        .iter()
        .any(|m| !m.head_name.is_empty() && m.head_name != *head_name)
    {
        return Err("户主姓名与由编号核验的户主不一致。".into());
    }
    let pick = |get: fn(&Member) -> &str, old: Option<&str>, fallback: &str| -> Result<String> {
        let listed: BTreeSet<_> = members.iter().map(get).filter(|s| !s.is_empty()).collect();
        if listed.len() > 1 || old.is_some_and(|s| listed.first().is_some_and(|v| *v != s)) {
            return Err("同户存在不同家庭名称或地址，历史家庭资料不会自动覆盖。".into());
        }
        Ok(old
            .or_else(|| listed.first().copied())
            .unwrap_or(fallback)
            .into())
    };
    let name = pick(
        |m| &m.family_name,
        home.as_ref().map(|h| h.name.as_str()),
        head_name,
    )?;
    let address = pick(
        |m| &m.address,
        home.as_ref().map(|h| h.address.as_str()),
        "",
    )?;
    Ok(Group {
        number: number.into(),
        home,
        members,
        name,
        address,
    })
}

fn plan(
    store: &LocalStorage,
    conn: &Connection,
    work: &Work,
    job: &Job,
) -> Result<(Preview, Vec<Group>, String)> {
    let today: String = conn
        .query_row("SELECT date('now','localtime')", [], |r| r.get(0))
        .map_err(sql_error)?;
    let mut rows = Vec::new();
    let mut pending = BTreeMap::<String, Vec<Member>>::new();
    let mut group_rows = BTreeMap::<String, Vec<usize>>::new();
    let mut homes = BTreeMap::<String, Vec<String>>::new();
    for (index, (row, cells)) in work.table.rows.iter().enumerate() {
        job.tick("check", index, work.table.rows.len())?;
        let key = |k| work.mapping.get(k).and_then(|i| cells.get(*i));
        let number = key("household_no")
            .and_then(|c| c.plain().ok().flatten())
            .filter(|(_, is_text)| *is_text)
            .map_or("", |(v, _)| v);
        let mut view = PreviewRow {
            row: *row,
            number: safe_label(number),
            name: String::new(),
            outcome: Outcome::Invalid,
            detail: String::new(),
        };
        if !number.is_empty() {
            group_rows.entry(number.into()).or_default().push(index);
        }
        let read = || -> Result<Member> {
            if number.is_empty()
                || number.chars().count() > 64
                || number.chars().any(char::is_control)
                || validation::scientific(number)
                || residents::normalized_id(number).is_some()
            {
                return Err("家庭编号须为可辨认的文本编号，勿使用身份证或科学计数法。".into());
            }
            let mut values = Values::new();
            for f in work.target.fields() {
                if let Some(value) = key(f.key).map(|c| c.value(f)).transpose()?.flatten() {
                    values.insert(f.key, value);
                }
            }
            member(conn, &store.population_keys, number, &values, index, &today)
        };
        match read() {
            Ok(m) => {
                view.name = safe_label(&m.name);
                view.outcome = if m.term.is_some() {
                    Outcome::Unchanged
                } else {
                    Outcome::Insert
                };
                view.detail = if m.term.is_some() {
                    "成员关系相同"
                } else {
                    "新增成员关系"
                }
                .into();
                homes.entry(m.id.clone()).or_default().push(number.into());
                pending.entry(number.into()).or_default().push(m);
            }
            Err(error) => view.detail = error,
        }
        rows.push(view);
    }
    let repeated: BTreeSet<_> = homes
        .values()
        .filter(|v| v.len() > 1)
        .flatten()
        .cloned()
        .collect();
    let mut groups = Vec::new();
    for (number, indices) in group_rows {
        let diagnostic = if repeated.contains(&number) {
            Some("档案重复或同一村民被分配至多个家庭。".into())
        } else if indices.iter().any(|&i| rows[i].outcome == Outcome::Invalid) {
            Some("同一家庭有异常行，整户未纳入。".into())
        } else {
            match group(conn, &number, pending.remove(&number).unwrap_or_default()) {
                Ok(group) => {
                    if group.home.is_none() {
                        for i in indices {
                            rows[i].detail = "新建家庭并建立成员关系".into();
                        }
                    }
                    groups.push(group);
                    continue;
                }
                Err(e) => Some(e),
            }
        };
        for i in indices {
            if rows[i].outcome != Outcome::Invalid {
                rows[i].outcome = Outcome::Invalid;
                rows[i].detail = diagnostic.clone().unwrap();
            }
        }
    }
    let mut counts = Counts::default();
    for row in &rows {
        counts.inc(row.outcome);
    }
    let mut scoped = BTreeMap::new();
    let raw = |cells: &[source::Cell], key: &str| {
        work.mapping
            .get(key)
            .and_then(|column| cells.get(*column))
            .map(|c| c.source_text().trim().to_owned())
            .unwrap_or_default()
    };
    let groupable = work.table.rows.iter().all(|(_, cells)| {
        let home = raw(cells, "household_no");
        let Ok(resident) = resolve_identity(
            conn,
            &store.population_keys,
            &raw(cells, "archive_no"),
            &raw(cells, "id_number"),
        ) else {
            return false;
        };
        !home.is_empty()
            && scoped
                .insert(resident, home.clone())
                .is_none_or(|old| old == home)
    }) && rows.iter().all(|row| row.number != "••••");
    let token = if counts.can_commit(work.valid_only && groupable) {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(store.import_preview.as_ref()).expect("fixed key");
        let body = zeroize::Zeroizing::new(
            serde_json::to_vec(&(
                "family/v1",
                work.source.digest(),
                &work.source.name,
                &work.sheet,
                work.table.header,
                &work.mapping,
                work.valid_only,
                &work.retry_batch,
                &today,
                &rows,
                &groups,
            ))
            .map_err(|_| "无法验证家庭导入预览。")?,
        );
        mac.update(&body);
        Some(STANDARD.encode(mac.finalize().into_bytes()))
    } else {
        None
    };
    Ok((
        Preview {
            rows,
            counts,
            token,
        },
        groups,
        today,
    ))
}

pub(super) fn preview(
    store: &LocalStorage,
    conn: &Connection,
    work: &Work,
    job: &Job,
) -> Result<Preview> {
    Ok(plan(store, conn, work, job)?.0)
}

pub(super) fn commit(
    store: &LocalStorage,
    conn: &mut Connection,
    work: &Work,
    token: &str,
    job: &Job,
) -> Result<String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let (preview, groups, today) = plan(store, &tx, work, job)?;
    if preview.token.as_deref() != Some(token) {
        return Err("请重新核对预览，整批未写入。".into());
    }
    let batch = id();
    tx.execute(
        "INSERT INTO import_batches(id,file_name,module,worksheet,source_sha256,total_rows)
        VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            batch,
            work.source.name,
            ENTITY,
            work.sheet,
            work.source.digest(),
            preview.rows.len() as i64
        ],
    )
    .map_err(sql_error)?;
    let mut recorded = Vec::new();
    let mut done = 0usize;
    for group in groups {
        if group.members.iter().all(|m| m.term.is_some()) {
            continue;
        }
        let new_house = group.home.is_none();
        let house = if let Some(home) = group.home {
            home.id
        } else {
            let house = households::save(
                &tx,
                None,
                households::HouseholdInput {
                    number: group.number,
                    name: group.name,
                    address: group.address,
                    remarks: String::new(),
                },
            )?;
            tx.execute(
                "UPDATE households SET source_import_batch_id=?1 WHERE id=?2",
                params![batch, house],
            )
            .map_err(sql_error)?;
            recorded.push(("households", house.clone()));
            house
        };
        let event = id();
        tx.execute("INSERT INTO household_events(id,event_type,old_household_id,new_household_id,event_date,source_import_batch_id)
            VALUES(?1,'adjust',?2,?3,?4,?5)",params![event,(!new_house).then_some(&house),house,today,batch]).map_err(sql_error)?;
        recorded.push(("household_events", event.clone()));
        for m in group.members.into_iter().filter(|m| m.term.is_none()) {
            job.tick("write", done, preview.counts.insert)?;
            let membership = id();
            tx.execute("INSERT INTO household_members(id,household_id,resident_id,relationship,is_head,start_date)
                VALUES(?1,?2,?3,?4,?5,?6)",params![membership,house,m.id,m.role,m.role=="head",today]).map_err(sql_error)?;
            let member_event = id();
            tx.execute(
                "INSERT INTO household_event_members(id,event_id,resident_id,new_membership_id)
                VALUES(?1,?2,?3,?4)",
                params![member_event, event, m.id, membership],
            )
            .map_err(sql_error)?;
            recorded.push((ENTITY, membership));
            recorded.push(("household_event_members", member_event));
            done += 1;
        }
    }
    let readers = KINDS
        .iter()
        .map(|&kind| {
            Ok((
                kind,
                (Records::new(&tx, kind)?, References::new(&tx, kind)?),
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    for (sequence, (kind, key)) in recorded.iter().enumerate() {
        job.tick("write", done, preview.counts.insert)?;
        let (rows, refs) = &readers[kind];
        let mut after = rows.get(&tx, key)?;
        after.references = Some(refs.digest(&tx, key)?);
        snapshots::write(
            &tx,
            &store.import_snapshots,
            &batch,
            kind,
            sequence + 1,
            key,
            None,
            &after,
        )?;
    }
    tx.execute(
        "UPDATE import_batches SET status='committed',inserted_rows=?2,invalid_rows=?3,finished_at=
        max(started_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1",
        params![batch, done as i64, preview.counts.invalid as i64],
    )
    .map_err(sql_error)?;
    super::batch_review::record(&tx, &store.import_preview, work, &batch, &preview.rows)?;
    audit(&tx, Target::HouseholdMembers, "import", Some(&batch))?;
    job.tick("write", done, preview.counts.insert)?;
    tx.commit().map_err(sql_error)?;
    Ok(batch)
}

pub(super) fn undo_kinds() -> [&'static str; 4] {
    KINDS
}

pub(super) fn expected_changes(
    conn: &Connection,
    batch: &str,
) -> Result<BTreeSet<(String, String)>> {
    let mut stmt=conn.prepare(
        "WITH events AS (SELECT id FROM household_events WHERE source_import_batch_id=?1),
         detail AS (SELECT id,new_membership_id FROM household_event_members WHERE event_id IN events)
         SELECT 'households',id FROM households WHERE source_import_batch_id=?1
         UNION ALL SELECT 'household_events',id FROM events
         UNION ALL SELECT 'household_event_members',id FROM detail
         UNION ALL SELECT 'household_members',new_membership_id FROM detail"
    ).map_err(sql_error)?;
    let rows = stmt
        .query_map([batch], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}
