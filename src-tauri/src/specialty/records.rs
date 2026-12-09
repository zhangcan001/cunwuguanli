use super::catalog::{self, display_field, Kind, LinkInfo, Table};
use super::{audit, id, sql_error, Result};
use rusqlite::{
    named_params, params, params_from_iter, types::Value, Connection, OptionalExtension,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(super) const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";
const REVISION: &str = "max(updated_at,strftime('%Y-%m-%dT%H:%M:%fZ',updated_at,'+0.001 seconds'),strftime('%Y-%m-%dT%H:%M:%fZ','now'))";
const PAGE: usize = 25;

pub(crate) const VOTER_STATUS: &str = "CASE WHEN p.registration_status='registered' AND p.qualification_status<>'eligible' THEN 'pending' ELSE p.registration_status END";

pub(super) type Input = BTreeMap<String, String>;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Filter {
    pub query: String,
    pub category: String,
    pub status: String,
    pub from: String,
    pub to: String,
    pub archived: bool,
    pub linked: Option<(String, String)>,
    pub outstanding: bool,
}

pub(super) struct Query<'a> {
    pub where_sql: String,
    pub order_sql: String,
    pub search: &'a str,
    filter: &'a Filter,
    category: &'a str,
    linked: &'a str,
}

impl<'a> Query<'a> {
    pub fn new(conn: &Connection, table: &Table, filter: &'a Filter) -> Result<Self> {
        let search = trim(&filter.query, 100)?;
        let category = trim(&filter.category, 200)?;
        date(conn, &filter.from)?;
        date(conn, &filter.to)?;
        if !filter.from.is_empty() && !filter.to.is_empty() && filter.from > filter.to {
            return Err("开始日期须早于或等于结束日期。".into());
        }
        let mut conditions = vec![if filter.archived {
            "p.deleted_at IS NOT NULL".to_string()
        } else {
            "p.deleted_at IS NULL".to_string()
        }];
        if filter.outstanding {
            if table.key != "collection_records" {
                return Err("欠缴条件仅适用于收缴记录。".into());
            }
            conditions.push("p.due_cents > p.paid_cents".into());
        }
        let status = table
            .status
            .map(|key| expression(table, key))
            .unwrap_or_else(|| "''".into());
        conditions.push(format!("(:status='' OR {status}=:status)"));
        if let Some(field) = table.category_filter() {
            conditions.push(format!("(:category='' OR p.{}=:category)", field.key));
        } else {
            conditions.push(":category=''".into());
        }
        let order_sql = if let Some(key) = table.date {
            conditions.push(format!(
                "(:start='' OR p.{key}>=:start) AND (:end='' OR p.{key}<=:end)"
            ));
            format!("p.{key} DESC,p.created_at DESC,p.id")
        } else {
            conditions.push("(:start='' AND :end='')".into());
            "p.created_at DESC,p.id".into()
        };
        let mut linked = "";
        if let Some((key, value)) = &filter.linked {
            let field = table.field(key).ok_or("关联筛选无效。")?;
            if !matches!(field.kind, Kind::Link(_)) || !valid_id(value) {
                return Err("关联筛选无效。".into());
            }
            linked = value;
            conditions.push(format!("p.{}=:linked", field.key));
        } else {
            conditions.push(":linked=''".into());
        }
        let searchable = table.columns.iter().filter_map(|key| {
            let field = display_field(table,key)?;
            match field.kind {
                Kind::Link(target) => {
                    let info = catalog::link(target);
                    Some(format!("EXISTS(SELECT 1 FROM {} r WHERE r.id=p.{} AND (instr({},:q)>0 OR instr(r.{},:q)>0))",
                        info.table,field.key,info.label,info.code))
                }
                Kind::Category => Some(format!("EXISTS(SELECT 1 FROM dict_items d JOIN dict_categories c ON c.id=d.category_id
                    WHERE c.code='civil_affairs_category' AND d.code=p.{} AND instr(d.name,:q)>0)",field.key)),
                Kind::Text | Kind::Date | Kind::Year | Kind::Month => Some(format!("instr(CAST(p.{} AS TEXT),:q)>0",field.key)),
                _ => None,
            }
        }).collect::<Vec<_>>();
        let amount = if table.module == "projects" && !search.is_empty() {
            scaled_number(search, Kind::Money)
                .ok()
                .map(|cents| format!(" OR p.budget_cents={cents}"))
                .unwrap_or_default()
        } else {
            String::new()
        };
        conditions.push(format!(
            "(:q='' OR instr(p.id,:q)>0{}{amount})",
            searchable
                .iter()
                .map(|cond| format!(" OR {cond}"))
                .collect::<String>()
        ));
        Ok(Self {
            where_sql: conditions.join(" AND "),
            order_sql,
            search,
            category,
            filter,
            linked,
        })
    }

    pub fn params(&self) -> [(&str, &dyn rusqlite::ToSql); 6] {
        [
            (":q", &self.search),
            (":category", &self.category),
            (":status", &self.filter.status),
            (":start", &self.filter.from),
            (":end", &self.filter.to),
            (":linked", &self.linked),
        ]
    }
}

fn expression(table: &Table, key: &str) -> String {
    if table.key == "collection_records" && matches!(key, "payment_status" | "unpaid_cents") {
        format!("(SELECT {key} FROM collection_balances WHERE id=p.id)")
    } else if table.key == "voter_registrations" && key == "registration_status" {
        VOTER_STATUS.into()
    } else {
        format!("p.{key}")
    }
}

fn select_value(table: &Table, key: &str) -> Result<String> {
    let field = display_field(table, key).ok_or("业务字段无效。")?;
    let expression = expression(table, key);
    Ok(if let Some((scale, digits)) = field.kind.precision() {
        format!("CASE WHEN {expression} IS NOT NULL THEN printf('%lld.%0{digits}lld',{expression}/{scale},{expression}%{scale}) END")
    } else {
        format!("CAST({expression} AS TEXT)")
    })
}

fn label_sql(table: &Table, key: &str, code: bool) -> Option<String> {
    let field = table.field(key)?;
    match field.kind {
        Kind::Link(target) => {
            let info = catalog::link(target);
            let expression = if code {
                format!("r.{}", info.code)
            } else {
                info.label.into()
            };
            Some(format!(
                "(SELECT {expression} FROM {} r WHERE r.id=p.{})",
                info.table, field.key
            ))
        }
        Kind::Category if !code => Some(format!(
            "(SELECT d.name FROM dict_items d JOIN dict_categories c ON c.id=d.category_id
            WHERE c.code='civil_affairs_category' AND d.code=p.{})",
            field.key
        )),
        _ => None,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub id: String,
    pub values: Input,
    pub labels: Input,
    pub revision: String,
    pub archived: bool,
}

impl Row {
    fn read(row: &rusqlite::Row<'_>, keys: &[&str], label_keys: &[&str]) -> rusqlite::Result<Self> {
        let mut values = Input::new();
        let mut labels = Input::new();
        for (index, key) in keys.iter().enumerate() {
            if let Some(value) = row.get::<_, Option<String>>(3 + index)? {
                values.insert((*key).into(), value);
            }
        }
        for (index, key) in label_keys.iter().enumerate() {
            if let Some(value) = row.get::<_, Option<String>>(3 + keys.len() + index)? {
                labels.insert((*key).into(), value);
            }
        }
        Ok(Self {
            id: row.get(0)?,
            revision: row.get(1)?,
            archived: row.get(2)?,
            values,
            labels,
        })
    }
}

pub(super) fn select_columns(
    table: &Table,
    keys: &[&str],
    codes: bool,
) -> Result<(String, Vec<&'static str>)> {
    let revision = if table.is_contract_link() {
        "COALESCE(p.deleted_at,p.created_at)"
    } else {
        "p.updated_at"
    };
    let mut expressions = vec![
        "p.id".into(),
        revision.into(),
        "p.deleted_at IS NOT NULL".into(),
    ];
    for key in keys {
        expressions.push(select_value(table, key)?);
    }
    let mut label_keys = Vec::new();
    for key in keys {
        if let Some(label) = label_sql(table, key, codes) {
            expressions.push(label);
            label_keys.push(display_field(table, key).expect("catalogued column").key);
        }
    }
    Ok((expressions.join(","), label_keys))
}

pub(super) fn detail(conn: &Connection, table: &Table, id: &str) -> Result<Row> {
    if !valid_id(id) {
        return Err("业务档案编号无效。".into());
    }
    let keys: Vec<_> = table.fields.iter().map(|field| field.key).collect();
    let (columns, labels) = select_columns(table, &keys, false)?;
    conn.query_row(
        &format!("SELECT {columns} FROM {} p WHERE p.id=?1", table.key),
        [id],
        |row| Row::read(row, &keys, &labels),
    )
    .map_err(sql_error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page {
    pub rows: Vec<Row>,
    pub total: i64,
    pub groups: Vec<(String, i64)>,
    pub totals: Vec<(String, String)>,
}

pub(super) fn list(conn: &Connection, table: &Table, filter: &Filter, offset: u32) -> Result<Page> {
    let query = Query::new(conn, table, filter)?;
    let (columns, labels) = select_columns(table, table.columns, false)?;
    let mut params = query.params().to_vec();
    let offset = i64::from(offset);
    params.push((":offset", &offset));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {columns} FROM {} p WHERE {} ORDER BY {} LIMIT {PAGE} OFFSET :offset",
            table.key, query.where_sql, query.order_sql
        ))
        .map_err(sql_error)?;
    let rows = stmt
        .query_map(params.as_slice(), |row| {
            Row::read(row, table.columns, &labels)
        })
        .map_err(sql_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql_error)?;
    let group = match table.key {
        "civil_affairs_cases" => Some("case_category"),
        "civil_affairs_support_records" => Some("support_type"),
        "women_service_records" | "family_service_records" | "health_service_records" => {
            Some("service_type")
        }
        "party_activities" | "women_activities" => Some("activity_type"),
        "land_parcels" => Some("land_type"),
        "collective_fund_records" | "public_records" => Some("category"),
        "collective_assets" => Some("asset_type"),
        "collective_resources" => Some("resource_type"),
        "governance_events" => Some("event_type"),
        "mediation_cases" => Some("case_type"),
        _ => table.status,
    };
    let groups = if let Some(key) = group {
        let base = expression(table, key);
        let expr = label_sql(table, key, false)
            .map(|name| format!("COALESCE({name},{base})"))
            .unwrap_or(base);
        let mut stmt = conn
            .prepare(&format!(
                "SELECT COALESCE({expr},'未填写'),count(*) FROM {} p WHERE {}
            GROUP BY {expr} ORDER BY count(*) DESC,1 LIMIT 8",
                table.key, query.where_sql
            ))
            .map_err(sql_error)?;
        let data = stmt
            .query_map(query.params().as_slice(), |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(sql_error)?;
        data.collect::<rusqlite::Result<_>>().map_err(sql_error)?
    } else {
        Vec::new()
    };
    let metrics = aggregate_columns(table);
    let extra: String = metrics
        .iter()
        .map(|(_, expression, _, _)| format!(",{expression}"))
        .collect();
    let (total, totals) = conn
        .query_row(
            &format!(
                "SELECT count(*){extra} FROM {} p WHERE {}",
                table.key, query.where_sql
            ),
            query.params().as_slice(),
            |row| {
                let totals = metrics
                    .iter()
                    .enumerate()
                    .map(|(index, (label, _, scale, digits))| {
                        let amount: i64 = row.get(index + 1)?;
                        let sign = if amount < 0 { "-" } else { "" };
                        let magnitude = amount.unsigned_abs();
                        let whole = magnitude / scale;
                        let decimal = magnitude % scale;
                        Ok((
                            label.to_string(),
                            format!("{sign}{whole}.{decimal:0digits$}"),
                        ))
                    })
                    .collect::<rusqlite::Result<_>>()?;
                Ok((row.get(0)?, totals))
            },
        )
        .map_err(sql_error)?;
    Ok(Page {
        rows,
        total,
        groups,
        totals,
    })
}

fn aggregate_columns(table: &Table) -> Vec<(&'static str, String, u64, usize)> {
    if table.key == "collective_fund_records" {
        return [
            (
                "收入合计（元）",
                "CASE WHEN p.direction='income' THEN p.amount_cents ELSE 0 END",
            ),
            (
                "支出合计（元）",
                "CASE WHEN p.direction='expense' THEN p.amount_cents ELSE 0 END",
            ),
            (
                "收支净额（元）",
                "CASE WHEN p.direction='income' THEN p.amount_cents ELSE -p.amount_cents END",
            ),
        ]
        .into_iter()
        .map(|(label, expr)| (label, format!("COALESCE(sum({expr}),0)"), 100, 2))
        .collect();
    }
    table
        .columns
        .iter()
        .filter(|key| {
            matches!(
                **key,
                "due_cents"
                    | "paid_cents"
                    | "unpaid_cents"
                    | "amount_cents"
                    | "area_milli_m2"
                    | "original_value_cents"
            )
        })
        .filter_map(|key| {
            let field = display_field(table, key)?;
            let (scale, digits) = field.kind.precision()?;
            Some((
                field.label,
                format!("COALESCE(sum({}),0)", expression(table, key)),
                scale as u64,
                digits,
            ))
        })
        .collect()
}

pub(super) fn export_rows(
    conn: &Connection,
    table: &Table,
    filter: &Filter,
    keys: &[&str],
    limit: usize,
) -> Result<Vec<Row>> {
    let query = Query::new(conn, table, filter)?;
    let (columns, labels) = select_columns(table, keys, true)?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {columns} FROM {} p WHERE {} ORDER BY {} LIMIT {}",
            table.key,
            query.where_sql,
            query.order_sql,
            limit + 1
        ))
        .map_err(sql_error)?;
    let rows: Vec<_> = stmt
        .query_map(query.params().as_slice(), |row| {
            Row::read(row, keys, &labels)
        })
        .map_err(sql_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql_error)?;
    if rows.len() > limit {
        return Err(format!("范围超过 {limit} 条，请缩小筛选条件。"));
    }
    Ok(rows)
}

pub(super) fn valid_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| id.to_string() == value)
}

pub(super) fn trim(value: &str, max: usize) -> Result<&str> {
    let value = value.trim();
    if value.contains('\0') || value.chars().count() > max {
        return Err(format!("文字长度不得超过 {max} 字，且不得含空字符。"));
    }
    Ok(value)
}

fn date(conn: &Connection, value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    if value.len() != 10
        || !conn
            .query_row("SELECT date(?1,'+0 days') IS ?1", [value], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(sql_error)?
    {
        return Err("请输入有效日期，格式为 YYYY-MM-DD。".into());
    }
    Ok(())
}

fn scaled_number(value: &str, kind: Kind) -> Result<i64> {
    let (scale, digits) = kind
        .precision()
        .expect("only fixed precision kinds are used");
    let error = if matches!(kind, Kind::Money) {
        "金额须为非负数，最多 2 位小数，整数部分限 10 位。"
    } else {
        "面积和数量须为非负数，最多 3 位小数，整数部分限 10 位。"
    };
    let (whole, decimal) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || whole.len() > 10
        || decimal.len() > digits
        || !whole
            .bytes()
            .chain(decimal.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(error.into());
    }
    let whole = whole.parse::<i64>().map_err(|_| error)?;
    let fraction =
        decimal.parse::<i64>().unwrap_or(0) * 10_i64.pow((digits - decimal.len()) as u32);
    Ok(whole * scale + fraction)
}

pub(super) fn lookup_ref(
    conn: &Connection,
    info: &LinkInfo,
    value: &str,
) -> Result<Option<String>> {
    if info.table == "residents" {
        let id = crate::population::archive_numbers::resolve(conn, value)?;
        return id.map_or(Ok(None), |id| {
            conn.query_row(
                "SELECT id FROM residents WHERE id=?1 AND deleted_at IS NULL",
                [&id],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_error)
        });
    }
    conn.query_row(
        &format!(
            "SELECT id FROM {} WHERE {}=?1 AND deleted_at IS NULL",
            info.table, info.code
        ),
        [value],
        |r| r.get(0),
    )
    .optional()
    .map_err(sql_error)
}

#[derive(Serialize)]
pub(crate) struct OptionRow {
    pub id: String,
    pub code: String,
    pub label: String,
}

pub(super) fn options(
    conn: &Connection,
    info: &LinkInfo,
    query: &str,
    active_households: bool,
) -> Result<Vec<OptionRow>> {
    let query = trim(query, 100)?;
    let active = if active_households {
        " AND r.household_status='active'"
    } else {
        ""
    };
    let mut stmt = conn.prepare(&format!("SELECT r.id,r.{code},COALESCE({label},r.{code}) FROM {table} r WHERE r.deleted_at IS NULL
        {active} AND (?1='' OR instr({label},?1)>0 OR instr(r.{code},?1)>0) ORDER BY 3,2 LIMIT 25",
        code=info.code,label=info.label,table=info.table)).map_err(sql_error)?;
    let rows = stmt
        .query_map([query], |r| {
            Ok(OptionRow {
                id: r.get(0)?,
                code: r.get(1)?,
                label: r.get(2)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn old_text<'a>(old: Option<&'a Row>, field: &str) -> &'a str {
    old.and_then(|row| row.values.get(field))
        .map(String::as_str)
        .unwrap_or_default()
}

fn typed(
    conn: &Connection,
    table: &Table,
    input: &Input,
    old: Option<&Row>,
) -> Result<BTreeMap<&'static str, Value>> {
    if input.keys().any(|key| table.field(key).is_none()) {
        return Err("业务字段无效。".into());
    }
    let mut values = BTreeMap::new();
    for field in table.fields {
        let value = input
            .get(field.key)
            .map(String::as_str)
            .unwrap_or_else(|| old_text(old, field.key));
        if old.is_some() && table.fixed_field(field.key) && value.trim() != old_text(old, field.key)
        {
            let note = if table.is_contract_link() {
                "请归档旧关联，再建立新关联。"
            } else {
                "需要更正主体、届次或期间时，请按新业务另建记录。"
            };
            return Err(format!("{}在建档后固定。{note}", field.label));
        }
        let result = || -> Result<Value> {
            let value = trim(
                value,
                match field.kind {
                    Kind::Notes => 2000,
                    Kind::Private => 500,
                    _ => 200,
                },
            )?;
            if value.is_empty() {
                if field.required {
                    return Err("请填写此字段。".into());
                }
                return Ok(Value::Null);
            }
            Ok(match field.kind {
                Kind::Text | Kind::Notes | Kind::Private => Value::Text(value.into()),
                Kind::Date => {
                    date(conn, value)?;
                    Value::Text(value.into())
                }
                Kind::Year | Kind::Month => {
                    let range = if matches!(field.kind, Kind::Year) {
                        1900..=9999
                    } else {
                        1..=12
                    };
                    let number = value
                        .parse::<i64>()
                        .ok()
                        .filter(|v| range.contains(v))
                        .ok_or("数值超出允许范围。")?;
                    Value::Integer(number)
                }
                Kind::Money | Kind::Measure => Value::Integer(scaled_number(value, field.kind)?),
                Kind::Choice(choices) => {
                    if let Some((code, _)) = choices
                        .iter()
                        .find(|(code, label)| value == *code || value == *label)
                    {
                        Value::Text((*code).into())
                    } else if value == old_text(old, field.key) {
                        Value::Text(value.into())
                    } else {
                        return Err("请选择有效选项。".into());
                    }
                }
                Kind::Link(target) => {
                    let sql = format!(
                        "SELECT EXISTS(SELECT 1 FROM {} WHERE id=?1 AND deleted_at IS NULL)",
                        catalog::link(target).table
                    );
                    if !valid_id(value)
                        || (!conn
                            .query_row(&sql, [value], |r| r.get::<_, bool>(0))
                            .map_err(sql_error)?
                            && (value != old_text(old, field.key)
                                || old.is_some_and(|row| row.archived)))
                    {
                        return Err("请关联已有且有效的档案。".into());
                    }
                    Value::Text(value.into())
                }
                Kind::Category => {
                    let allowed=conn.query_row("SELECT EXISTS(SELECT 1 FROM dict_items d JOIN dict_categories c ON c.id=d.category_id
                        WHERE c.code='civil_affairs_category' AND c.deleted_at IS NULL AND d.code=?1 AND d.is_enabled=1 AND d.deleted_at IS NULL)",
                        [value],|r|r.get::<_,bool>(0)).map_err(sql_error)?;
                    if !allowed && value != old_text(old, field.key) {
                        return Err("请选择已启用的民政类别。".into());
                    }
                    Value::Text(value.into())
                }
            })
        }();
        values.insert(
            field.key,
            result.map_err(|error| format!("{} · {error}", field.label))?,
        );
    }
    Ok(values)
}

fn text<'a>(values: &'a BTreeMap<&str, Value>, key: &str) -> &'a str {
    match values.get(key) {
        Some(Value::Text(s)) => s,
        _ => "",
    }
}

fn cents(values: &BTreeMap<&str, Value>, key: &str) -> i64 {
    match values.get(key) {
        Some(Value::Integer(s)) => *s,
        _ => 0,
    }
}

fn validate(
    conn: &Connection,
    table: &Table,
    row_id: &str,
    values: &mut BTreeMap<&'static str, Value>,
    old: Option<&Row>,
) -> Result<()> {
    let resident = text(values, "resident_id").to_owned();
    let household = text(values, "household_id").to_owned();
    if table.field("resident_id").is_some()
        && table.field("household_id").is_some()
        && resident.is_empty() == household.is_empty()
    {
        return Err("办理主体须且只能选择个人或家庭之一。".into());
    }
    if matches!(table.key, "party_fee_records" | "party_activity_members") {
        let found=conn.query_row("SELECT EXISTS(SELECT 1 FROM party_profiles WHERE resident_id=?1 AND deleted_at IS NULL)",
            [&resident],|r|r.get::<_,bool>(0)).map_err(sql_error)?;
        if !found {
            return Err("请先为该人员建立党员档案。".into());
        }
    }
    if table.key == "party_branches" {
        let parent = text(values, "parent_branch_id");
        let cycle=conn.query_row("WITH RECURSIVE chain(id) AS (
            SELECT ?1 UNION SELECT p.parent_branch_id FROM party_branches p JOIN chain c ON c.id=p.id WHERE p.parent_branch_id IS NOT NULL)
            SELECT EXISTS(SELECT 1 FROM chain WHERE id=?2)",params![parent,row_id],|r|r.get::<_,bool>(0)).map_err(sql_error)?;
        if cycle {
            return Err("上级支部不能形成循环关系。".into());
        }
    }
    if table.key == "collection_projects" {
        let locked = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM collection_projects p JOIN collection_records r
            ON r.project_id=p.id WHERE p.id=?1 AND (p.year<>?2 OR p.subject_type<>?3))",
                params![row_id, cents(values, "year"), text(values, "subject_type")],
                |r| r.get::<_, bool>(0),
            )
            .map_err(sql_error)?;
        if locked {
            return Err("项目已有缴费历史，请为新年度或新主体类型另建项目。".into());
        }
    }
    if table.key == "collection_records" {
        if !household.is_empty() && old.is_none() {
            let active = conn
                .query_row(
                    "SELECT household_status='active' FROM households WHERE id=?1",
                    [&household],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(sql_error)?;
            if !active {
                return Err("请选择有效家庭。已并户的档案仅保留原有账目。".into());
            }
        }
        let project = text(values, "project_id");
        let (subject,standard):(String,i64)=conn.query_row("SELECT subject_type,standard_cents FROM collection_projects WHERE id=?1 AND deleted_at IS NULL",
            [project],|r|Ok((r.get(0)?,r.get(1)?))).map_err(sql_error)?;
        if (subject == "resident") == resident.is_empty() {
            return Err("档案主体须与收缴项目的主体类型一致。".into());
        }
        values.insert("subject_type", Value::Text(subject));
        if matches!(values.get("due_cents"), Some(Value::Null)) {
            values.insert("due_cents", Value::Integer(standard));
        }
    }
    if matches!(table.key, "collection_records" | "party_fee_records") {
        let paid = cents(values, "paid_cents");
        if paid > 0 && text(values, "payment_date").is_empty() {
            return Err("录入实缴金额时须填写缴费日期。".into());
        }
        if paid == 0 && !text(values, "receipt_no").is_empty() {
            return Err("实缴金额大于 0 才能填写收据号。".into());
        }
        values.insert("paid_cents", Value::Integer(paid));
        if table.key == "party_fee_records" {
            let payment = if paid >= cents(values, "due_cents") {
                "paid"
            } else if paid > 0 {
                "partial"
            } else {
                "unpaid"
            };
            values.insert("status", Value::Text(payment.into()));
        }
    }
    if table.key == "voter_registrations" && text(values, "registration_status") == "registered" {
        if text(values, "qualification_status") != "eligible" {
            return Err("确认具备选民资格后才能登记。".into());
        }
        if text(values, "registration_date").is_empty() {
            return Err("登记状态为已登记时须填写登记日期。".into());
        }
    }
    if table.key == "health_service_records"
        && !text(values, "next_visit_date").is_empty()
        && text(values, "next_visit_date") < text(values, "service_date")
    {
        return Err("下次随访日期须晚于或等于服务日期。".into());
    }
    match table.key {
        "collective_fund_records" if cents(values, "amount_cents") < 1 => {
            return Err("资金收支金额须大于零。".into())
        }
        "collective_resources" => {
            let quantity = matches!(values.get("quantity_milli"), Some(Value::Integer(_)));
            let area = matches!(values.get("area_milli_m2"), Some(Value::Integer(_)));
            if (!area && !quantity) || quantity == text(values, "quantity_unit").is_empty() {
                return Err("资源须填写面积或数量。填写数量时须同时填写计量单位。".into());
            }
        }
        "collective_contract_links"
            if text(values, "asset_id").is_empty() == text(values, "resource_id").is_empty() =>
        {
            return Err("一条合同关联须且只能选择一项资产或一项资源。".into())
        }
        "visit_records"
            if text(values, "visitor_resident_id").is_empty()
                == text(values, "external_visitor").is_empty() =>
        {
            return Err("请选一条走访人档案或填写一位外部走访人。".into())
        }
        "mediation_participants"
            if resident.is_empty() == text(values, "external_name").is_empty() =>
        {
            return Err("请选一条参与人档案或填写一位外部参与人。".into())
        }
        "mediation_cases"
            if !text(values, "follow_up_date").is_empty()
                && text(values, "follow_up_date") < text(values, "case_date") =>
        {
            return Err("计划回访日期须晚于或等于受理日期。".into())
        }
        "mediation_cases"
            if old.is_some() && text(values, "case_date") != old_text(old, "case_date") =>
        {
            let earlier = conn.query_row("SELECT EXISTS(SELECT 1 FROM mediation_actions WHERE case_id=?1 AND deleted_at IS NULL AND action_date<?2)", params![row_id, text(values, "case_date")], |r|r.get::<_,bool>(0)).map_err(sql_error)?;
            if earlier {
                return Err("受理日期不能晚于已有调解或回访记录。".into());
            }
        }
        "mediation_actions"
            if old.is_none()
                || text(values, "action_date") != old_text(old, "action_date")
                || text(values, "case_id") != old_text(old, "case_id") =>
        {
            let case_date: String = conn
                .query_row(
                    "SELECT case_date FROM mediation_cases WHERE id=?1",
                    [text(values, "case_id")],
                    |r| r.get(0),
                )
                .map_err(sql_error)?;
            if text(values, "action_date") < case_date.as_str() {
                return Err("调解或回访日期须晚于或等于受理日期。".into());
            }
        }
        "public_records"
            if text(values, "status") == "published" && text(values, "public_date").is_empty() =>
        {
            return Err("记录为已公开时须填写公开日期。".into())
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn save(
    conn: &Connection,
    table: &Table,
    row: Option<(&str, &str)>,
    input: &Input,
    batch: Option<&str>,
) -> Result<String> {
    write(conn, table, row, input, batch, false)
}

pub(super) fn restore(
    conn: &Connection,
    table: &Table,
    row: (&str, &str),
    input: &Input,
) -> Result<String> {
    if !table.restorable() {
        return Err("此栏目不支持恢复归档记录。".into());
    }
    write(conn, table, Some(row), input, None, true)
}

fn write(
    conn: &Connection,
    table: &Table,
    row: Option<(&str, &str)>,
    input: &Input,
    batch: Option<&str>,
    restoring: bool,
) -> Result<String> {
    let old = row
        .map(|(key, revision)| -> Result<Row> {
            let record = detail(conn, table, key)?;
            if record.archived != restoring || record.revision != revision {
                return Err("记录已变动，请重新打开核对。".into());
            }
            Ok(record)
        })
        .transpose()?;
    let row_id = old.as_ref().map(|r| r.id.clone()).unwrap_or_else(id);
    // Keep the historical columns intact. A new archive needs no project tracking metadata.
    let mut project_input;
    let input = if table.module == "projects"
        && old.is_none()
        && batch.is_none()
        && !input.contains_key("project_no")
    {
        if input
            .get("budget_cents")
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err("请填写项目金额。".into());
        }
        project_input = input.clone();
        project_input.insert("project_no".into(), row_id.clone());
        project_input.insert("location".into(), "见归档资料".into());
        project_input.insert("construction_content".into(), "见归档资料".into());
        project_input.insert("status".into(), "completed".into());
        &project_input
    } else {
        input
    };
    let mut values = typed(conn, table, input, old.as_ref())?;
    validate(conn, table, &row_id, &mut values, old.as_ref())?;
    if restoring {
        values.insert("deleted_at", Value::Null);
    }
    if table.is_contract_link() {
        if old.is_some() {
            return Ok(row_id);
        }
    } else if let Some(batch) = batch {
        values.insert("source_import_batch_id", Value::Text(batch.into()));
    }
    if old.is_some() {
        let setters = values
            .keys()
            .map(|key| format!("{key}=?"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "UPDATE {} SET {setters},updated_at={REVISION} WHERE id=?",
            table.key
        );
        let mut params: Vec<_> = values.values().cloned().collect();
        params.push(Value::Text(row_id.clone()));
        conn.execute(&sql, params_from_iter(params))
            .map_err(sql_error)?;
    } else {
        let columns = values.keys().copied().collect::<Vec<_>>().join(",");
        let marks = vec!["?"; values.len()].join(",");
        let sql = format!("INSERT INTO {} (id,{columns}) VALUES(?,{marks})", table.key);
        conn.execute(
            &sql,
            params_from_iter(
                std::iter::once(Value::Text(row_id.clone())).chain(values.into_values()),
            ),
        )
        .map_err(sql_error)?;
    }
    if batch.is_none() {
        audit(
            conn,
            table,
            if restoring {
                "restore"
            } else if old.is_some() {
                "update"
            } else {
                "create"
            },
            Some(&row_id),
            None,
        )?;
    }
    Ok(row_id)
}

pub(super) fn archive(
    conn: &Connection,
    table: &Table,
    row_id: &str,
    revision: &str,
) -> Result<()> {
    let record = detail(conn, table, row_id)?;
    if record.archived || record.revision != revision {
        return Err("记录已变动，请重新打开核对。".into());
    }
    if table.key == "party_profiles" {
        let used=conn.query_row("SELECT EXISTS(SELECT 1 FROM party_fee_records WHERE resident_id=?1 AND deleted_at IS NULL
            UNION ALL SELECT 1 FROM party_activity_members WHERE resident_id=?1 AND deleted_at IS NULL)",
            [old_text(Some(&record),"resident_id")],|r|r.get::<_,bool>(0)).map_err(sql_error)?;
        if used {
            return Err("仍有关联党费或党建活动参与记录，请先处理这些记录。".into());
        }
    }
    let mut refs = conn
        .prepare(
            "SELECT s.name,f.\"from\" FROM sqlite_schema s JOIN pragma_foreign_key_list(s.name) f
        WHERE s.type='table' AND f.\"table\"=?1 AND f.\"to\"='id'",
        )
        .map_err(sql_error)?;
    let refs = refs
        .query_map([table.key], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(sql_error)?;
    for item in refs {
        let (owner, field) = item.map_err(sql_error)?;
        let owner = format!("\"{}\"", owner.replace('"', "\"\""));
        let field = format!("\"{}\"", field.replace('"', "\"\""));
        if conn
            .query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM {owner} WHERE {field}=?1 AND deleted_at IS NULL)"
                ),
                [row_id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(sql_error)?
        {
            return Err("仍有其他有效记录引用此记录，请先处理这些关联。".into());
        }
    }
    let revision = if table.is_contract_link() {
        String::new()
    } else {
        format!(",updated_at={REVISION}")
    };
    conn.execute(
        &format!(
            "UPDATE {} SET deleted_at={NOW}{revision} WHERE id=?1",
            table.key
        ),
        [row_id],
    )
    .map_err(sql_error)?;
    audit(conn, table, "archive", Some(row_id), None)
}

pub(super) fn print_sheet(conn: &Connection, kind: &str, key: &str) -> Result<super::PrintSheet> {
    if !valid_id(key) {
        return Err("记录编号无效。".into());
    }
    if kind == "election_batches" {
        let name: String = conn
            .query_row(
                "SELECT name FROM election_batches WHERE id=?1 AND deleted_at IS NULL",
                [key],
                |r| r.get(0),
            )
            .map_err(sql_error)?;
        let mut stmt=conn.prepare("SELECT r.archive_no,r.name,coalesce(v.registration_date,'') FROM voter_registrations v
            JOIN residents r ON r.id=v.resident_id WHERE v.deleted_at IS NULL AND r.deleted_at IS NULL
            AND v.batch_id=:batch AND v.qualification_status='eligible' AND v.registration_status='registered'
            ORDER BY r.name,r.archive_no LIMIT 3001").map_err(sql_error)?;
        let rows = stmt
            .query_map(named_params! {":batch":key}, |r| {
                Ok(vec![r.get(0)?, r.get(1)?, r.get(2)?])
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        if rows.len() > 3000 {
            return Err("名单超过 3,000 人，请使用选民登记导出后分批打印。".into());
        }
        Ok(super::PrintSheet {
            title: format!("{name} · 选民名单"),
            columns: vec!["档案编号", "姓名", "登记日期"],
            rows,
        })
    } else if kind == "collection_records" {
        let rec = detail(conn, catalog::find(kind)?, key)?;
        if rec.archived || old_text(Some(&rec), "receipt_no").is_empty() {
            return Err("记录须有效，且已填写收据号。".into());
        }
        let subject = rec
            .labels
            .get("resident_id")
            .or_else(|| rec.labels.get("household_id"))
            .cloned()
            .unwrap_or_default();
        let project = rec.labels.get("project_id").cloned().unwrap_or_default();
        let rows = vec![vec![
            old_text(Some(&rec), "receipt_no").into(),
            project,
            subject,
            old_text(Some(&rec), "paid_cents").into(),
            old_text(Some(&rec), "payment_date").into(),
        ]];
        Ok(super::PrintSheet {
            title: "缴费收据".into(),
            columns: vec!["收据号", "项目", "缴费主体", "实缴（元）", "缴费日期"],
            rows,
        })
    } else if matches!(kind, "meeting_records" | "public_records") {
        print_collective(conn, catalog::find(kind)?, key)
    } else {
        Err("此栏目没有打印模板。".into())
    }
}

fn print_collective(conn: &Connection, table: &Table, key: &str) -> Result<super::PrintSheet> {
    let rec = detail(conn, table, key)?;
    if table.key == "public_records" && old_text(Some(&rec), "status") == "draft" {
        return Err("公开草稿尚未确认，不能作为公开材料打印。".into());
    }
    let (name, fields): (&str, &[&str]) = if table.key == "meeting_records" {
        (
            "name",
            &[
                "meeting_no",
                "meeting_type",
                "meeting_date",
                "location",
                "status",
                "attendee_notes",
                "agenda",
                "content",
                "conclusion",
            ],
        )
    } else {
        (
            "title",
            &[
                "public_no",
                "category",
                "meeting_id",
                "public_date",
                "status",
                "content",
            ],
        )
    };
    let mut rows: Vec<_> = fields
        .iter()
        .filter_map(|key| {
            let field = table.field(key)?;
            let value = rec
                .labels
                .get(*key)
                .map(String::as_str)
                .unwrap_or_else(|| old_text(Some(&rec), key));
            let display = field
                .kind
                .choices()
                .iter()
                .find(|(code, _)| *code == value)
                .map_or(value, |(_, label)| *label);
            (!display.is_empty()).then(|| vec![field.label.into(), display.to_owned()])
        })
        .collect();
    if table.key == "meeting_records" {
        let mut stmt=conn.prepare("SELECT r.name,COALESCE(m.role_code,''),m.deleted_at IS NOT NULL
            FROM meeting_participants m JOIN residents r ON r.id=m.resident_id
            WHERE m.meeting_id=?1 AND (m.deleted_at IS NULL OR ?2) ORDER BY r.name,r.archive_no LIMIT 1001")
            .map_err(sql_error)?;
        let participants = stmt
            .query_map(params![key, rec.archived], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        if participants.len() > 1000 {
            return Err("参会人员超过 1,000 条，请分别导出参会名单和会议记录。".into());
        }
        for (person, role, archived) in participants {
            let status = if archived { "（已归档）" } else { "" };
            let role = if role.is_empty() {
                String::new()
            } else {
                format!(" · {role}")
            };
            rows.push(vec!["参会人员".into(), format!("{person}{role}{status}")]);
        }
    }
    if rec.archived {
        rows.push(vec!["归档状态".into(), "已归档".into()]);
    }
    let title = format!("{} · {}", old_text(Some(&rec), name), table.label);
    Ok(super::PrintSheet {
        title,
        columns: vec!["项目", "内容"],
        rows,
    })
}
