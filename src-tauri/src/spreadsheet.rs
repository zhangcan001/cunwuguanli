pub(crate) mod batch_review;
mod family;
pub(crate) mod issues;
pub(crate) mod jobs;
#[cfg(test)]
mod performance;
pub(crate) mod snapshots;
pub(crate) mod source;
#[cfg(test)]
mod tests;
pub(crate) mod validation;

use crate::{
    population::{access, households, residents, sql_error, PopulationKeys, Result},
    security::Secret,
    storage::LocalStorage,
    DatabaseState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, Mac};
use jobs::Job;
pub(crate) use jobs::SpreadsheetJobs;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use snapshots::{Records, References, Snapshot};
use source::{Source, Table};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Mapping = BTreeMap<String, usize>;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Target {
    Residents,
    Households,
    HouseholdMembers,
}

struct Field {
    key: &'static str,
    label: &'static str,
    aliases: &'static [&'static str],
    required: bool,
}

const fn field(
    key: &'static str,
    label: &'static str,
    aliases: &'static [&'static str],
    required: bool,
) -> Field {
    Field {
        key,
        label,
        aliases,
        required,
    }
}

const RESIDENT_FIELDS: &[Field] = &[
    field(
        "archive_no",
        "个人档案编号",
        &["档案编号", "编号", "个人编号"],
        false,
    ),
    field(
        "name",
        "姓名",
        &[
            "村民姓名",
            "人员姓名",
            "姓名（全称）",
            "登记姓名",
            "村民姓名（全称）",
            "姓名(全称)",
        ],
        true,
    ),
    field("gender", "性别", &[], false),
    field("birth_date", "出生日期", &["出生年月日", "生日"], false),
    field("resident_status", "人口状态", &["状态", "人员状态"], false),
    field(
        "registered_address",
        "户籍地址",
        &["户籍所在地", "户口地址"],
        false,
    ),
    field(
        "current_address",
        "现住址",
        &["住址", "居住地址", "现居住地址"],
        false,
    ),
    field("hukou_type", "户籍性质", &["户口性质"], false),
    field("hukou_status", "户籍状态", &["户口状态"], false),
    field("residence_status", "居住状态", &[], false),
    field("education_level", "文化程度", &["学历"], false),
    field("occupation", "职业", &[], false),
    field("remarks", "备注", &["说明"], false),
    field(
        "id_number",
        "身份证号码",
        &[
            "身份证",
            "身份证号",
            "证件号码",
            "公民身份号码",
            "居民身份证号码",
        ],
        false,
    ),
    field(
        "phone",
        "联系电话",
        &["电话", "手机号", "手机号码", "联系方式"],
        false,
    ),
];
const HOUSEHOLD_FIELDS: &[Field] = &[
    field(
        "household_no",
        "家庭档案编号",
        &["家庭编号", "户号", "档案编号", "编号"],
        true,
    ),
    field("household_name", "家庭名称", &["户名", "名称"], true),
    field("address", "家庭住址", &["家庭地址", "住址", "地址"], false),
    field("remarks", "备注", &["说明"], false),
];
const FAMILY_FIELDS: &[Field] = &[
    field("household_no", "家庭档案编号", &["家庭编号", "户号"], true),
    field(
        "archive_no",
        "个人档案编号",
        &["个人编号", "村民档案编号", "档案编号"],
        false,
    ),
    field("name", "村民姓名", &["姓名", "成员姓名"], false),
    field(
        "id_number",
        "身份证号码",
        &["身份证", "身份证号", "公民身份号码"],
        false,
    ),
    field(
        "relationship",
        "与户主关系",
        &["与户主的关系", "家庭关系", "成员关系"],
        true,
    ),
    field("head_flag", "是否户主", &[], false),
    field("head_name", "户主姓名", &["户主"], false),
    field("household_name", "家庭名称", &["户名"], false),
    field(
        "address",
        "家庭住址",
        &["家庭地址", "户地址", "地址"],
        false,
    ),
];
const HOUSEHOLD_STATUS: Field = field("household_status", "家庭状态", &[], false);

impl Target {
    fn table(self) -> &'static str {
        match self {
            Self::Residents => "residents",
            Self::Households => "households",
            Self::HouseholdMembers => "household_members",
        }
    }
    fn fields(self) -> &'static [Field] {
        match self {
            Self::Residents => RESIDENT_FIELDS,
            Self::Households => HOUSEHOLD_FIELDS,
            Self::HouseholdMembers => FAMILY_FIELDS,
        }
    }
    fn is_resident(self) -> bool {
        self == Self::Residents
    }
    fn name(self) -> &'static str {
        match self {
            Self::Residents | Self::HouseholdMembers => "name",
            Self::Households => "household_name",
        }
    }
    fn number(self) -> &'static str {
        self.fields()[0].key
    }
}

impl std::str::FromStr for Target {
    type Err = String;
    fn from_str(module: &str) -> Result<Self> {
        match module {
            "residents" => Ok(Self::Residents),
            "households" => Ok(Self::Households),
            "household_members" => Ok(Self::HouseholdMembers),
            _ => Err("导入目标无效。".into()),
        }
    }
}

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn audit(conn: &Connection, target: Target, action: &str, batch: Option<&str>) -> Result<()> {
    conn.execute(
        "INSERT INTO operation_logs(id,module,action,outcome,import_batch_id) VALUES(?1,?2,?3,'success',?4)",
        params![id(),target.table(),action,batch],
    ).map_err(sql_error)?;
    Ok(())
}

#[derive(Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Insert,
    Update,
    Unchanged,
    Duplicate,
    Invalid,
}

#[derive(Serialize)]
struct PreviewRow {
    row: u32,
    number: String,
    name: String,
    outcome: Outcome,
    detail: String,
}

#[derive(Default, Serialize)]
struct Counts {
    insert: usize,
    update: usize,
    unchanged: usize,
    duplicate: usize,
    invalid: usize,
}

impl Counts {
    fn inc(&mut self, outcome: Outcome) {
        *match outcome {
            Outcome::Insert => &mut self.insert,
            Outcome::Update => &mut self.update,
            Outcome::Unchanged => &mut self.unchanged,
            Outcome::Duplicate => &mut self.duplicate,
            Outcome::Invalid => &mut self.invalid,
        } += 1;
    }
    fn can_commit(&self, valid_only: bool) -> bool {
        self.insert + self.update > 0 && (valid_only || self.duplicate + self.invalid == 0)
    }
}

#[derive(Serialize)]
pub(crate) struct Preview {
    rows: Vec<PreviewRow>,
    counts: Counts,
    token: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Request {
    target: Target,
    name: String,
    data: String,
    sheet: String,
    mapping: Mapping,
    #[serde(alias = "headerRange")]
    header_range: Option<source::HeaderRange>,
}

struct Work {
    target: Target,
    source: Source,
    sheet: String,
    mapping: Mapping,
    table: Table,
    valid_only: bool,
    retry_batch: Option<String>,
}

impl Work {
    fn parse(request: Request) -> Result<Self> {
        let Request {
            target,
            name,
            data,
            sheet,
            mapping,
            header_range,
        } = request;
        let source = Source::new(name, data)?;
        let table = source.worksheet(&sheet, &source::population_fields(target), header_range)?;
        if table.needs_header_confirmation {
            return Err("表头位置不确定，请先手动应用起止行。".into());
        }
        source::validate_mapping(target, &table.headers, &mapping)?;
        if target == Target::HouseholdMembers
            && !mapping.contains_key("archive_no")
            && !mapping.contains_key("id_number")
        {
            return Err("家庭关系导入必须映射个人档案编号或身份证号码。".into());
        }
        if table.rows.is_empty() {
            return Err("没有可导入的数据行。".into());
        }
        Ok(Self {
            target,
            source,
            sheet,
            mapping,
            table,
            valid_only: false,
            retry_batch: None,
        })
    }
}

type Values<'a> = BTreeMap<&'static str, &'a str>;

fn pick<'a>(
    values: &Values<'a>,
    old: Option<&'a Snapshot>,
    key: &str,
    default: &'a str,
) -> &'a str {
    values
        .get(key)
        .copied()
        .or_else(|| old.map(|s| s.text(key)))
        .unwrap_or(default)
}

fn apply(
    conn: &Connection,
    keys: &PopulationKeys,
    target: Target,
    values: &Values<'_>,
    previous: Option<&Snapshot>,
    batch: Option<&str>,
    expected_number: &str,
) -> Result<String> {
    let value = |key| pick(values, previous, key, "").to_owned();
    let source_number = pick(values, previous, target.number(), "").to_owned();
    let name = value(target.name());
    if residents::normalized_id(&source_number).is_some()
        || residents::normalized_id(&name).is_some()
    {
        return Err("姓名或档案编号看似身份证号码，请检查字段映射。".into());
    }
    let old_id = previous.map(|s| s.text("id").to_owned());
    if target.is_resident() {
        let gender = match pick(values, previous, "gender", "unknown") {
            "男" | "M" | "m" | "male" => "male",
            "女" | "F" | "f" | "female" => "female",
            "未知" | "未填写" | "unknown" => "unknown",
            custom if !values.contains_key("gender") => custom,
            _ => return Err("性别请填写男、女或未知。".into()),
        };
        let status = match pick(values, previous, "resident_status", "active") {
            "正常" | "在册" | "active" => "active",
            "迁出" | "moved_out" => "moved_out",
            "死亡" | "deceased" => "deceased",
            custom if !values.contains_key("resident_status") => custom,
            _ => return Err("人口状态请填写正常、迁出或死亡。".into()),
        };
        let birth = value("birth_date");
        let birth_date = if values.contains_key("birth_date") {
            validation::date(&birth).map_err(|reason| format!("出生日期：{reason}"))?
        } else {
            birth
        };
        let is_new = old_id.is_none();
        let id = residents::save_in(
            conn,
            keys,
            old_id,
            residents::ResidentInput {
                name,
                gender: gender.into(),
                birth_date,
                status: status.into(),
                registered_address: value("registered_address"),
                current_address: value("current_address"),
                hukou_type: value("hukou_type"),
                hukou_status: value("hukou_status"),
                residence_status: value("residence_status"),
                education_level: value("education_level"),
                occupation: value("occupation"),
                remarks: value("remarks"),
                id_number: values.get("id_number").map(|v| (*v).to_owned()),
                phone: values.get("phone").map(|v| (*v).to_owned()),
                event_type: None,
                event_date: None,
            },
            batch,
        )?;
        if is_new {
            use crate::population::archive_numbers;
            if archive_numbers::code(archive_numbers::last_issued(conn)?)? != expected_number {
                return Err("编号已变动，请重新预览。".into());
            }
            archive_numbers::add_source_alias(conn, &id, &source_number)?;
        }
        Ok(id)
    } else {
        households::save(
            conn,
            old_id,
            households::HouseholdInput {
                number: source_number,
                name,
                address: value("address"),
                remarks: value("remarks"),
            },
        )
    }
}

fn lookup(conn: &Connection, target: Target, column: &str, value: &str) -> Result<Option<String>> {
    if target == Target::Residents && column == "archive_no" {
        return crate::population::archive_numbers::resolve(conn, value);
    }
    conn.prepare_cached(&format!(
        "SELECT id FROM {} WHERE {column}=?1 LIMIT 1",
        target.table()
    ))
    .map_err(sql_error)?
    .query_row([value], |row| row.get(0))
    .optional()
    .map_err(sql_error)
}

fn safe_label(value: &str) -> String {
    if residents::normalized_id(value).is_some() {
        "••••".into()
    } else {
        value.chars().take(100).collect()
    }
}

struct RowPlan<'a> {
    view: PreviewRow,
    values: Values<'a>,
    previous: Option<Snapshot>,
}

fn plan<'a>(
    conn: &mut Transaction<'_>,
    keys: &PopulationKeys,
    work: &'a Work,
    records: &Records,
    job: &Job,
) -> Result<Vec<RowPlan<'a>>> {
    use crate::population::archive_numbers;
    let mut plans = Vec::with_capacity(work.table.rows.len());
    let mut claimed_numbers = BTreeSet::new();
    let mut claimed_ids = BTreeSet::new();
    let mut new_names = BTreeMap::new();
    let target = work.target;
    // Replan under the writer lock on commit. Any change in the numbers invalidates the preview.
    let mut serial = if target.is_resident() {
        archive_numbers::last_issued(conn)?
    } else {
        0
    };
    for (index, (row, cells)) in work.table.rows.iter().enumerate() {
        job.tick("check", index, work.table.rows.len())?;
        let mut view = PreviewRow {
            row: *row,
            number: String::new(),
            name: String::new(),
            outcome: Outcome::Invalid,
            detail: String::new(),
        };
        let read = || -> Result<Values<'_>> {
            let mut values = Values::new();
            for field in target.fields() {
                if let Some(cell) = work
                    .mapping
                    .get(field.key)
                    .and_then(|index| cells.get(*index))
                {
                    if let Some(value) = cell.value(field)? {
                        values.insert(field.key, value);
                    }
                }
            }
            Ok(values)
        };
        let values = match read() {
            Ok(values) => values,
            Err(error) => {
                view.detail = error;
                plans.push(RowPlan {
                    view,
                    values: Values::new(),
                    previous: None,
                });
                continue;
            }
        };
        let number = values.get(target.number()).copied().unwrap_or("");
        let name = values.get(target.name()).copied().unwrap_or("");
        view.number = safe_label(number);
        view.name = safe_label(name);
        let mut previous = None;
        let mut validate = || -> Result<Option<String>> {
            let number_hit = if number.is_empty() {
                None
            } else {
                lookup(conn, target, target.number(), number)?
            };
            let identity = if let Some(raw) = values.get("id_number") {
                let (clear, _, _) = validation::id_info(raw)?;
                Some(residents::fingerprint(keys, "id", &clear))
            } else {
                None
            };
            let id_hit = identity
                .as_deref()
                .map(|value| lookup(conn, target, "id_number_hmac", value))
                .transpose()?
                .flatten();
            if let Some(id) = number_hit.as_ref().or(id_hit.as_ref()) {
                let known = records.get(conn, id)?;
                let prior_identifier = known.text("id_number_hmac");
                let conflict = id_hit.as_ref().is_some_and(|hit| hit != id)
                    || (!number.is_empty() && number_hit.as_deref() != Some(id.as_str()))
                    || identity.as_ref().is_some_and(|value| {
                        !prior_identifier.is_empty() && prior_identifier != value
                    });
                if conflict || !known.text("deleted_at").is_empty() {
                    view.outcome = Outcome::Duplicate;
                    return Err(
                        "编号与身份证指向不同档案、证件不符或档案已归档，请人工核对。".into(),
                    );
                }
                previous = Some(known);
            }
            if (!number.is_empty() && !claimed_numbers.insert(number.to_owned()))
                || identity
                    .as_ref()
                    .is_some_and(|value| !claimed_ids.insert(value.clone()))
            {
                view.outcome = Outcome::Duplicate;
                return Err("同一来源中出现重复档案编号或身份证。".into());
            }
            if let Some(known) = previous.as_ref() {
                let key = known.text("id");
                if !claimed_ids.insert(key.to_owned()) {
                    view.outcome = Outcome::Duplicate;
                    return Err("同一来源中有多行指向该档案。".into());
                }
            } else if target.is_resident() && !name.is_empty() {
                let unidentified = identity.is_none();
                let earlier_unidentified = new_names.get(name).copied();
                let ambiguous_existing: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM residents WHERE name=?1
                        AND (?2 OR id_number_hmac IS NULL))",
                        params![name, unidentified],
                        |row| row.get(0),
                    )
                    .map_err(sql_error)?;
                if earlier_unidentified == Some(true)
                    || (unidentified && earlier_unidentified.is_some())
                    || ambiguous_existing
                {
                    view.outcome = Outcome::Duplicate;
                    return Err("发现无法按身份证区分的同名村民，请人工核对。".into());
                }
                new_names.insert(name, unidentified);
            }
            Ok(previous
                .as_ref()
                .map(|snapshot| snapshot.text("id").to_owned()))
        };
        match validate() {
            Err(error) => view.detail = error,
            Ok(existing) => {
                if let Some(old) = previous.as_ref() {
                    if target.is_resident() || view.number.is_empty() {
                        view.number = safe_label(old.text(target.number()));
                    }
                    if view.name.is_empty() {
                        view.name = safe_label(old.text(target.name()));
                    }
                }
                let auto_number = target.is_resident() && previous.is_none();
                if auto_number {
                    match archive_numbers::code(serial + 1) {
                        Ok(code) => view.number = code,
                        Err(error) => {
                            view.detail = error;
                            plans.push(RowPlan {
                                view,
                                values,
                                previous,
                            });
                            continue;
                        }
                    }
                }
                let mut savepoint = conn.savepoint().map_err(sql_error)?;
                if auto_number {
                    archive_numbers::prepare_preview(&savepoint, serial + 1)?;
                }
                let preview = apply(
                    &savepoint,
                    keys,
                    target,
                    &values,
                    previous.as_ref(),
                    None,
                    &view.number,
                )
                .and_then(|id| records.get(&savepoint, &id));
                savepoint.rollback().map_err(sql_error)?;
                savepoint.commit().map_err(sql_error)?;
                match preview {
                    Err(error) => view.detail = error,
                    Ok(_) if existing.is_none() => {
                        view.outcome = Outcome::Insert;
                        view.detail = if auto_number {
                            serial += 1;
                            "新增档案，自动编号"
                        } else {
                            "新增档案"
                        }
                        .into();
                    }
                    Ok(after) => {
                        let old = previous.as_ref().expect("existing row");
                        if old.unchanged(&after) {
                            view.outcome = Outcome::Unchanged;
                            view.detail = "档案内容相同".into();
                        } else {
                            view.outcome = Outcome::Update;
                            view.detail = target
                                .fields()
                                .iter()
                                .filter(|field| {
                                    let key = match field.key {
                                        "id_number" => "id_number_hmac",
                                        "phone" => "phone_hmac",
                                        key => key,
                                    };
                                    after.row[key] != old.row[key]
                                })
                                .map(|field| field.label)
                                .collect::<Vec<_>>()
                                .join("、");
                        }
                    }
                }
            }
        }
        if target.is_resident()
            && values.contains_key("id_number")
            && matches!(
                view.outcome,
                Outcome::Insert | Outcome::Update | Outcome::Unchanged
            )
            && (pick(&values, previous.as_ref(), "birth_date", "").is_empty()
                || matches!(
                    pick(&values, previous.as_ref(), "gender", "unknown"),
                    "unknown" | "未知" | "未填写"
                ))
        {
            view.detail
                .push_str("；警告：出生日期或性别未填写，未按证件自动补填。");
        }
        plans.push(RowPlan {
            view,
            values,
            previous,
        });
    }
    if work.valid_only {
        // If a bad row shares an identifier or name with a candidate, keep both
        // out of the partial batch; do not silently select the first duplicate.
        let failed_keys = work
            .table
            .rows
            .iter()
            .zip(&plans)
            .filter(|(_, plan)| matches!(plan.view.outcome, Outcome::Duplicate | Outcome::Invalid))
            .flat_map(|((_, cells), _)| import_row_keys(work, cells))
            .collect::<BTreeSet<_>>();
        for ((_, cells), plan) in work.table.rows.iter().zip(&mut plans) {
            if matches!(plan.view.outcome, Outcome::Insert | Outcome::Update)
                && import_row_keys(work, cells)
                    .iter()
                    .any(|key| failed_keys.contains(key))
            {
                plan.view.outcome = Outcome::Duplicate;
                plan.view.detail = "与异常行共享档案标识，相关记录均未纳入。".into();
            }
        }
    }
    job.tick("check", plans.len(), plans.len())?;
    Ok(plans)
}

fn import_row_keys(work: &Work, cells: &[source::Cell]) -> Vec<(&'static str, String)> {
    [work.target.number(), work.target.name(), "id_number"]
        .into_iter()
        .filter_map(|field| {
            let value = work
                .mapping
                .get(field)
                .and_then(|i| cells.get(*i))?
                .source_text()
                .trim();
            if value.is_empty() {
                return None;
            }
            Some((
                field,
                if field == "id_number" {
                    value.to_ascii_uppercase()
                } else {
                    value.to_owned()
                },
            ))
        })
        .collect()
}

fn summarize(key: &Secret, work: &Work, plans: &[RowPlan<'_>]) -> Result<(Counts, Option<String>)> {
    let mut counts = Counts::default();
    for row in plans {
        counts.inc(row.view.outcome);
    }
    // Identifier conflicts can connect rows under different input keys. Do not
    // partially write a population batch when the planner detects this ambiguity.
    let token = if counts.can_commit(work.valid_only) && counts.duplicate == 0 {
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_ref()).expect("fixed HMAC key");
        let prefix = serde_json::to_vec(&(
            work.target.table(),
            &work.source.name,
            work.source.digest(),
            &work.sheet,
            work.table.header,
            work.valid_only,
            &work.retry_batch,
            &work.mapping,
        ))
        .map_err(|_| "无法验证导入预览。")?;
        mac.update(&prefix);
        for row in plans {
            mac.update(&[0]);
            let state = zeroize::Zeroizing::new(
                serde_json::to_vec(&(&row.view, &row.previous))
                    .map_err(|_| "无法验证导入预览。")?,
            );
            mac.update(&state);
        }
        Some(STANDARD.encode(mac.finalize().into_bytes()))
    } else {
        None
    };
    Ok((counts, token))
}

fn preview(store: &LocalStorage, conn: &mut Connection, work: &Work, job: &Job) -> Result<Preview> {
    if work.target == Target::HouseholdMembers {
        return family::preview(store, conn, work, job);
    }
    let mut tx = conn.transaction().map_err(sql_error)?;
    let records = Records::new(&tx, work.target.table())?;
    let plans = plan(&mut tx, &store.population_keys, work, &records, job)?;
    let (counts, token) = summarize(&store.import_preview, work, &plans)?;
    Ok(Preview {
        rows: plans.into_iter().map(|row| row.view).collect(),
        counts,
        token,
    })
}

fn commit(
    store: &LocalStorage,
    conn: &mut Connection,
    work: &Work,
    token: &str,
    job: &Job,
) -> Result<String> {
    if work.target == Target::HouseholdMembers {
        return family::commit(store, conn, work, token, job);
    }
    let target = work.target;
    let mut tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let records = Records::new(&tx, target.table())?;
    let plans = plan(&mut tx, &store.population_keys, work, &records, job)?;
    let (counts, valid_token) = summarize(&store.import_preview, work, &plans)?;
    if valid_token.as_deref() != Some(token) {
        return Err("预览已失效或存在待处理的行，请重新预览。".into());
    }
    let batch = id();
    tx.execute(
        "INSERT INTO import_batches(id,file_name,module,worksheet,source_sha256,total_rows)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            batch,
            work.source.name,
            target.table(),
            work.sheet,
            work.source.digest(),
            plans.len() as i64
        ],
    )
    .map_err(sql_error)?;
    let refs = References::new(&tx, target.table())?;
    for (index, row) in plans
        .iter()
        .filter(|row| matches!(row.view.outcome, Outcome::Insert | Outcome::Update))
        .enumerate()
    {
        job.tick("write", index, counts.insert + counts.update)?;
        let previous = row.previous.as_ref();
        let id = apply(
            &tx,
            &store.population_keys,
            target,
            &row.values,
            previous,
            Some(&batch),
            &row.view.number,
        )
        .map_err(|error| format!("第 {} 行导入失败，整批未写入。{error}", row.view.row))?;
        tx.execute(
            &format!(
                "UPDATE {} SET source_import_batch_id=?1 WHERE id=?2",
                target.table()
            ),
            params![batch, id],
        )
        .map_err(sql_error)?;
        let mut after = records.get(&tx, &id)?;
        after.references = Some(refs.digest(&tx, &id)?);
        snapshots::write(
            &tx,
            &store.import_snapshots,
            &batch,
            target.table(),
            index + 1,
            &id,
            previous,
            &after,
        )?;
    }
    tx.execute(
        "UPDATE import_batches SET status='committed',inserted_rows=?2,updated_rows=?3,invalid_rows=?4,
        finished_at=max(started_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1",
        params![batch, counts.insert as i64, counts.update as i64, (counts.invalid+counts.duplicate) as i64],
    )
    .map_err(sql_error)?;
    batch_review::record(
        &tx,
        &store.import_preview,
        work,
        &batch,
        plans.iter().map(|row| &row.view),
    )?;
    audit(&tx, target, "import", Some(&batch))?;
    job.tick(
        "write",
        counts.insert + counts.update,
        counts.insert + counts.update,
    )?;
    tx.commit().map_err(sql_error)?;
    Ok(batch)
}

#[derive(Serialize)]
pub(crate) struct FieldOption {
    key: &'static str,
    label: &'static str,
    required: bool,
    importable: bool,
    exportable: bool,
}

#[tauri::command]
pub(crate) fn spreadsheet_fields(target: Target) -> Vec<FieldOption> {
    let mut fields: Vec<_> = target
        .fields()
        .iter()
        .map(|field| FieldOption {
            key: field.key,
            label: field.label,
            required: field.required,
            importable: true,
            exportable: target != Target::HouseholdMembers
                && !matches!(field.key, "id_number" | "phone"),
        })
        .collect();
    if target == Target::Households {
        fields.push(FieldOption {
            key: HOUSEHOLD_STATUS.key,
            label: HOUSEHOLD_STATUS.label,
            required: false,
            importable: false,
            exportable: true,
        });
    }
    fields
}

#[tauri::command]
pub(crate) async fn spreadsheet_inspect(name: String, data: String) -> Result<Vec<String>> {
    blocking(move || Source::new(name, data)?.sheets()).await
}

async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(action)
        .await
        .map_err(|_| "表格处理失败。")?
}

#[tauri::command]
pub(crate) async fn spreadsheet_headers(
    target: Target,
    name: String,
    data: String,
    sheet: String,
    header_range: Option<source::HeaderRange>,
) -> Result<source::Headers> {
    blocking(move || {
        let fields = source::population_fields(target);
        let table = Source::new(name, data)?.worksheet(&sheet, &fields, header_range)?;
        Ok(source::headers(table, &fields, Vec::new()))
    })
    .await
}

#[tauri::command]
pub(crate) fn spreadsheet_cancel(
    state: tauri::State<'_, SpreadsheetJobs>,
    job_id: String,
) -> Result<()> {
    state.cancel(&job_id)
}

#[tauri::command]
pub(crate) async fn spreadsheet_preview(
    app: tauri::AppHandle,
    request: Request,
    valid_only: Option<bool>,
    retry_batch: Option<String>,
    job_id: String,
    progress: tauri::ipc::Channel<jobs::Progress>,
) -> Result<Preview> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let mut work = Work::parse(request)?;
        work.valid_only = valid_only.unwrap_or(false);
        access(&app.state::<DatabaseState>(), |store, conn| {
            if let Some(batch) = retry_batch {
                batch_review::select_retry(conn, &store.import_preview, &mut work, batch)?;
            }
            preview(store, conn, &work, &job)
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn spreadsheet_commit(
    app: tauri::AppHandle,
    request: Request,
    token: String,
    valid_only: Option<bool>,
    retry_batch: Option<String>,
    job_id: String,
    progress: tauri::ipc::Channel<jobs::Progress>,
) -> Result<String> {
    use tauri::Manager;
    let job = app.state::<SpreadsheetJobs>().start(job_id, progress)?;
    blocking(move || {
        job.tick("read", 0, 0)?;
        let mut work = Work::parse(request)?;
        work.valid_only = valid_only.unwrap_or(false);
        access(&app.state::<DatabaseState>(), |store, conn| {
            if let Some(batch) = retry_batch {
                batch_review::select_retry(conn, &store.import_preview, &mut work, batch)?;
            }
            commit(store, conn, &work, &token, &job)
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Batch {
    id: String,
    file: String,
    module: String,
    sheet: String,
    status: String,
    total: i64,
    inserted: i64,
    updated: i64,
    finished_at: String,
    reverted_at: Option<String>,
    invalid: i64,
}

#[tauri::command]
pub(crate) fn spreadsheet_batches(
    state: tauri::State<'_, DatabaseState>,
    offset: u32,
    batch: Option<String>,
) -> Result<Vec<Batch>> {
    let batch = batch.unwrap_or_default();
    if !batch.is_empty() && Uuid::parse_str(&batch).is_err() {
        return Err("批次编号无效。".into());
    }
    access(&state, |_, conn| {
        let mut stmt = conn.prepare("SELECT id,file_name,module,COALESCE(worksheet,''),status,total_rows,inserted_rows,
            updated_rows,finished_at,reverted_at,invalid_rows FROM import_batches WHERE status IN ('committed','reverted')
            AND module IN ('residents','households','household_members') AND (?2='' OR id=?2)
            ORDER BY rowid DESC LIMIT 25 OFFSET ?1").map_err(sql_error)?;
        let rows = stmt
            .query_map(params![offset, batch], |r| {
                Ok(Batch {
                    id: r.get(0)?,
                    file: r.get(1)?,
                    module: r.get(2)?,
                    sheet: r.get(3)?,
                    status: r.get(4)?,
                    total: r.get(5)?,
                    inserted: r.get(6)?,
                    updated: r.get(7)?,
                    finished_at: r.get(8)?,
                    reverted_at: r.get(9)?,
                    invalid: r.get(10)?,
                })
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
    })
}

#[tauri::command]
pub(crate) async fn spreadsheet_export_issues(
    app: tauri::AppHandle,
    request: Request,
    include_original: bool,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        let work = Work::parse(request)?;
        access(&app.state::<DatabaseState>(), |store, conn| {
            let checked = preview(store, conn, &work, &Job::default())?;
            let labels = work
                .target
                .fields()
                .iter()
                .map(|f| f.label)
                .collect::<Vec<_>>();
            issues::workbook(
                &work.table.rows,
                &work.table.headers,
                &labels,
                checked
                    .rows
                    .iter()
                    .filter(|r| matches!(r.outcome, Outcome::Invalid | Outcome::Duplicate))
                    .map(|r| (r.row, r.detail.as_str())),
                include_original,
            )
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn spreadsheet_undo(app: tauri::AppHandle, batch: String) -> Result<()> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |store, conn| {
            snapshots::undo(conn, &store.import_snapshots, &batch)
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn spreadsheet_templates(
    state: tauri::State<'_, DatabaseState>,
    target: Target,
) -> Result<Vec<source::Template>> {
    access(&state, |_, conn| source::templates(conn, target.table()))
}

#[tauri::command]
pub(crate) async fn spreadsheet_save_template(
    app: tauri::AppHandle,
    target: Target,
    template_name: String,
    name: String,
    data: String,
    sheet: String,
    mapping: Mapping,
    header_range: Option<source::HeaderRange>,
) -> Result<()> {
    use tauri::Manager;
    blocking(move || {
        save_template(
            &app.state::<DatabaseState>(),
            target,
            template_name,
            name,
            data,
            sheet,
            mapping,
            header_range,
        )
    })
    .await
}

fn save_template(
    state: &DatabaseState,
    target: Target,
    template_name: String,
    name: String,
    data: String,
    sheet: String,
    mapping: Mapping,
    header_range: Option<source::HeaderRange>,
) -> Result<()> {
    let template_name = template_name.trim();
    if template_name.is_empty()
        || template_name.chars().count() > 60
        || template_name.contains('\0')
    {
        return Err("请输入 1 至 60 字的模板名称。".into());
    }
    let table = Source::new(name, data)?.worksheet(
        &sheet,
        &source::population_fields(target),
        header_range,
    )?;
    if table.needs_header_confirmation {
        return Err("请先确认实际表头。".into());
    }
    source::validate_mapping(target, &table.headers, &mapping)?;
    if target == Target::HouseholdMembers
        && !mapping.contains_key("archive_no")
        && !mapping.contains_key("id_number")
    {
        return Err("家庭关系导入必须映射个人档案编号或身份证号码。".into());
    }
    access(state, |_, conn| {
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM import_field_mappings WHERE module=?1 AND name<>?2
            AND deleted_at IS NULL",
                params![target.table(), template_name],
                |r| r.get(0),
            )
            .map_err(sql_error)?;
        if count >= 50 {
            return Err("每类档案最多保留 50 个映射模板，可用同名覆盖已有模板。".into());
        }
        let headers = serde_json::to_string(&table.headers).map_err(|_| "无法保存模板。")?;
        let mapping = serde_json::to_string(&mapping).map_err(|_| "无法保存模板。")?;
        conn.execute("INSERT INTO import_field_mappings(id,module,name,source_headers_json,mapping_json)
            VALUES(?1,?2,?3,?4,?5) ON CONFLICT(module,name) DO UPDATE SET source_headers_json=excluded.source_headers_json,
            mapping_json=excluded.mapping_json,deleted_at=NULL,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![id(),target.table(),template_name,headers,mapping]).map_err(sql_error)?;
        Ok(())
    })
}

const EXPORT_LIMIT: usize = 10_000;

fn export(conn: &Connection, target: Target, columns: Vec<String>, query: &str) -> Result<Vec<u8>> {
    if target == Target::HouseholdMembers {
        return Err("请选择家庭档案或村民档案导出。".into());
    }
    let mut seen = BTreeSet::new();
    let fields = columns
        .iter()
        .map(|key| {
            let field = target
                .fields()
                .iter()
                .find(|f| f.key == key)
                .or_else(|| {
                    (target == Target::Households && key == HOUSEHOLD_STATUS.key)
                        .then_some(&HOUSEHOLD_STATUS)
                })
                .ok_or("导出字段无效。")?;
            if matches!(field.key, "id_number" | "phone") || !seen.insert(key) {
                return Err("导出字段无效。");
            }
            Ok(field)
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if fields.is_empty() || query.chars().count() > 100 || query.contains('\0') {
        return Err("请选择导出列，筛选条件限 100 字。".into());
    }
    let column_sql = fields.iter().map(|f| f.key).collect::<Vec<_>>().join(",");
    let alias_filter = if target.is_resident() {
        " OR EXISTS (SELECT 1 FROM resident_archive_aliases a WHERE a.alias=?1 AND a.resident_id=residents.id)"
    } else {
        ""
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {column_sql} FROM {} WHERE deleted_at IS NULL
        AND (?1='' OR instr({},?1)>0 OR instr({},?1)>0{alias_filter}) ORDER BY {},id LIMIT ?2",
            target.table(),
            target.name(),
            target.number(),
            target.number()
        ))
        .map_err(sql_error)?;
    let mut rows = stmt
        .query(params![query.trim(), EXPORT_LIMIT as i64 + 1])
        .map_err(sql_error)?;
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    let writer_error = |_| "无法生成 XLSX 文件。";
    sheet
        .set_name(if target.is_resident() {
            "村民档案"
        } else {
            "家庭档案"
        })
        .map_err(writer_error)?;
    sheet.set_freeze_panes(1, 0).map_err(writer_error)?;
    let heading = rust_xlsxwriter::Format::new()
        .set_bold()
        .set_font_color(rust_xlsxwriter::Color::White)
        .set_background_color(rust_xlsxwriter::Color::RGB(0x1D4B89));
    for (index, field) in fields.iter().enumerate() {
        sheet
            .write_string_with_format(0, index as u16, field.label, &heading)
            .map_err(writer_error)?;
        sheet
            .set_column_width(index as u16, 20)
            .map_err(writer_error)?;
    }
    let mut index = 0;
    while let Some(row) = rows.next().map_err(sql_error)? {
        index += 1;
        if index > EXPORT_LIMIT {
            return Err("单次导出最多 10,000 条，请添加筛选条件。".into());
        }
        for (col, _) in fields.iter().enumerate() {
            let value: Option<String> = row.get(col).map_err(sql_error)?;
            if let Some(value) = value {
                sheet
                    .write_string(index as u32, col as u16, value)
                    .map_err(writer_error)?;
            }
        }
    }
    book.save_to_buffer()
        .map_err(|_| "无法生成 XLSX 文件。".into())
}

#[tauri::command]
pub(crate) async fn spreadsheet_export(
    app: tauri::AppHandle,
    target: Target,
    columns: Vec<String>,
    query: String,
) -> Result<String> {
    use tauri::Manager;
    blocking(move || {
        access(&app.state::<DatabaseState>(), |_, conn| {
            let bytes = export(conn, target, columns, &query)?;
            audit(conn, target, "export_workbook", None)?;
            Ok(STANDARD.encode(bytes))
        })
    })
    .await
}
