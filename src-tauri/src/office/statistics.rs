#[cfg(test)]
mod tests;

use super::*;
use serde::Deserialize;

const GROUP_LIMIT: usize = 500;

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Report {
    key: &'static str,
    label: &'static str,
    dates: bool,
    groups: &'static [(&'static str, &'static str)],
    value: Option<&'static str>,
}

const REPORTS: &[Report] = &[
    Report {
        key: "residents",
        label: "村民档案",
        dates: false,
        groups: &[
            ("status", "人口状态"),
            ("gender", "性别"),
            ("age", "年龄段"),
        ],
        value: None,
    },
    Report {
        key: "households",
        label: "家庭与成员",
        dates: false,
        groups: &[("status", "家庭状态"), ("size", "当前成员数")],
        value: None,
    },
    Report {
        key: "civil",
        label: "民政对象",
        dates: true,
        groups: &[("category", "对象类别"), ("status", "认定状态")],
        value: None,
    },
    Report {
        key: "party",
        label: "党员档案",
        dates: true,
        groups: &[("branch", "所属支部"), ("status", "组织状态")],
        value: None,
    },
    Report {
        key: "women",
        label: "妇联服务",
        dates: true,
        groups: &[("category", "服务类别"), ("month", "服务月份")],
        value: None,
    },
    Report {
        key: "voters",
        label: "选民登记",
        dates: true,
        groups: &[("batch", "选举届次"), ("status", "登记状态")],
        value: None,
    },
    Report {
        key: "land",
        label: "地块面积",
        dates: false,
        groups: &[("category", "土地类型"), ("status", "地块状态")],
        value: Some("面积（㎡）"),
    },
    Report {
        key: "funds",
        label: "集体资金净额",
        dates: true,
        groups: &[
            ("category", "收支类别"),
            ("month", "发生月份"),
            ("direction", "收支方向"),
        ],
        value: Some("净额（元）"),
    },
    Report {
        key: "collections",
        label: "收缴欠款",
        dates: false,
        groups: &[("year", "项目年度"), ("status", "缴费状态")],
        value: Some("欠缴（元）"),
    },
    Report {
        key: "governance",
        label: "村务治理事件",
        dates: true,
        groups: &[("category", "事项类别"), ("status", "办理状态")],
        value: None,
    },
    Report {
        key: "public",
        label: "村务公开",
        dates: true,
        groups: &[("category", "公开类别"), ("month", "公开月份")],
        value: None,
    },
];

#[tauri::command]
pub(crate) fn office_reports() -> &'static [Report] {
    REPORTS
}

#[derive(Deserialize)]
pub(crate) struct Filter {
    report: String,
    group: String,
    from: String,
    to: String,
}

#[derive(Serialize)]
pub(crate) struct Row {
    pub label: String,
    pub count: i64,
    pub value: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Data {
    pub title: &'static str,
    pub heading: &'static str,
    pub measure: Option<&'static str>,
    pub total: i64,
    pub rows: Vec<Row>,
}

struct Parts {
    report: &'static Report,
    heading: &'static str,
    table: &'static str,
    date_key: Option<&'static str>,
    measurement: &'static str,
    scale: usize,
    label: String,
    period: String,
}

fn report_parts(conn: &Connection, filter: &Filter) -> Result<Parts> {
    let report = REPORTS
        .iter()
        .find(|r| r.key == filter.report)
        .ok_or("统计范围无效。")?;
    let heading = report
        .groups
        .iter()
        .find(|(key, _)| *key == filter.group)
        .map(|(_, title)| *title)
        .ok_or("分组维度无效。")?;
    date(conn, &filter.from)?;
    date(conn, &filter.to)?;
    if !filter.from.is_empty() && !filter.to.is_empty() && filter.from > filter.to {
        return Err("统计开始日期须早于或等于截止日期。".into());
    }
    if !report.dates && (!filter.from.is_empty() || !filter.to.is_empty()) {
        return Err("该范围使用当前档案快照。".into());
    }
    let (table,date_key,measurement,scale)=match report.key{
        "residents"=>("residents p",None,"0",0),
        "households"=>("households p",None,"0",0),
        "civil"=>("civil_affairs_cases p",Some("p.recognition_date"),"0",0),
        "party"=>("party_profiles p",Some("p.joined_date"),"0",0),
        "women"=>("women_service_records p",Some("p.service_date"),"0",0),
        "voters"=>("voter_registrations p JOIN election_batches b ON b.id=p.batch_id",Some("p.registration_date"),"0",0),
        "land"=>("land_parcels p",None,"p.area_milli_m2",3),
        "funds"=>("collective_fund_records p",Some("p.record_date"),"CASE p.direction WHEN 'income' THEN p.amount_cents ELSE -p.amount_cents END",2),
        "collections"=>("collection_records p JOIN collection_balances b ON b.id=p.id JOIN collection_projects c ON c.id=p.project_id",
            None,"b.unpaid_cents",2),
        "governance"=>("governance_events p",Some("p.event_date"),"0",0),
        "public"=>("public_records p",Some("p.public_date"),"0",0),
        _=>unreachable!(),
    };
    let voter_status = format!("CASE {} WHEN 'registered' THEN '已登记' WHEN 'pending' THEN '待登记' WHEN 'withdrawn' THEN '已撤销' END", crate::specialty::VOTER_STATUS);
    let label=match (report.key,filter.group.as_str()) {
        ("residents","status")=>"CASE p.resident_status WHEN 'active' THEN '正常' WHEN 'moved_out' THEN '迁出' WHEN 'deceased' THEN '死亡' ELSE p.resident_status END",
        ("residents","gender")=>"CASE p.gender WHEN 'male' THEN '男' WHEN 'female' THEN '女' ELSE '未填写' END",
        ("residents","age")=>"CASE WHEN p.birth_date IS NULL THEN '未填写' WHEN p.birth_date>date('now','localtime','-18 years') THEN '0–17 岁'
            WHEN p.birth_date>date('now','localtime','-60 years') THEN '18–59 岁' ELSE '60 岁及以上' END",
        ("households","size")=>"(SELECT CAST(count(*) AS TEXT) || ' 人' FROM household_members m WHERE m.household_id=p.id AND m.is_current=1 AND m.deleted_at IS NULL)",
        ("households","status")=>"CASE p.household_status WHEN 'active' THEN '正常' WHEN 'merged' THEN '已并户' ELSE p.household_status END",
        ("civil","category")=>"COALESCE((SELECT d.name FROM dict_items d JOIN dict_categories c ON c.id=d.category_id WHERE c.code='civil_affairs_category' AND d.code=p.case_category),p.case_category)",
        ("party","branch")=>"(SELECT name FROM party_branches WHERE id=p.branch_id)",
        ("women","category")=>"p.service_type",
        ("voters","batch")=>"b.batch_no || ' · ' || b.name",
        ("voters","status")=>&voter_status,
        ("land","category")=>"p.land_type",
        ("funds","direction")=>"CASE p.direction WHEN 'income' THEN '收入' ELSE '支出' END",
        ("collections","year")=>"CAST(c.year AS TEXT)",
        ("collections","status")=>"CASE b.payment_status WHEN 'paid' THEN '已缴清' WHEN 'partial' THEN '部分缴纳' ELSE '未缴' END",
        ("governance","category")=>"p.event_type",
        (_,"category")=>"p.category",
        (_,"month")=>match report.key { "women"=>"substr(p.service_date,1,7)","funds"=>"substr(p.record_date,1,7)",_=>"substr(p.public_date,1,7)" },
        ("party","status")=>"CASE p.status WHEN 'probation' THEN '预备党员' WHEN 'active' THEN '正式党员' WHEN 'transferred' THEN '已转出' WHEN 'inactive' THEN '其他' ELSE p.status END",
        ("civil","status")=>"CASE p.status WHEN 'pending' THEN '待认定' WHEN 'active' THEN '有效' WHEN 'suspended' THEN '暂停' WHEN 'closed' THEN '已结束' ELSE p.status END",
        ("land","status")=>"CASE p.status WHEN 'active' THEN '在册' WHEN 'pending' THEN '待核实' WHEN 'inactive' THEN '停用' ELSE p.status END",
        (_,"status")=>"CASE p.status WHEN 'pending' THEN '待办理' WHEN 'active' THEN '进行中' WHEN 'completed' THEN '已完成' WHEN 'closed' THEN '已关闭' ELSE p.status END",
        _=>unreachable!(),
    };
    let period = date_key
        .map(|date| format!("AND (?1='' OR {date}>=?1) AND (?2='' OR {date}<=?2)"))
        .unwrap_or_else(|| "AND ?1='' AND ?2=''".into());
    Ok(Parts {
        report,
        heading,
        table,
        date_key,
        measurement,
        scale,
        label: label.to_owned(),
        period,
    })
}

fn report_query(conn: &Connection, filter: &Filter) -> Result<Data> {
    let Parts {
        report,
        heading,
        table,
        measurement,
        scale,
        label,
        period,
        ..
    } = report_parts(conn, filter)?;
    let ordering = if filter.group == "month" || filter.group == "year" {
        "label"
    } else {
        "count(*) DESC,label"
    };
    let mut stmt=conn.prepare(&format!("SELECT COALESCE(NULLIF({label},''),'未填写') AS label,count(*),COALESCE(sum({measurement}),0)
        FROM {table} WHERE p.deleted_at IS NULL {period} GROUP BY label ORDER BY {ordering} LIMIT {}",GROUP_LIMIT+1)).map_err(error)?;
    let rows = stmt
        .query_map(params![filter.from, filter.to], |r| {
            let raw = r.get::<_, i64>(2)?;
            let value = (scale > 0).then(|| fixed(i128::from(raw), scale));
            Ok(Row {
                label: r.get(0)?,
                count: r.get(1)?,
                value,
            })
        })
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    if rows.len() > GROUP_LIMIT {
        return Err("分组超过 500 项，请缩小统计日期范围。".into());
    }
    Ok(Data {
        title: report.label,
        heading,
        measure: report.value,
        total: rows.iter().map(|r| r.count).sum(),
        rows,
    })
}

pub(super) fn fixed(value: i128, digits: usize) -> String {
    if digits == 0 {
        return value.to_string();
    }
    let magnitude = value.unsigned_abs();
    let scale = 10_u128.pow(digits as u32);
    let whole = magnitude / scale;
    let decimal = magnitude % scale;
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{whole}.{decimal:0digits$}")
}

#[tauri::command]
pub(crate) fn office_statistics(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
) -> Result<Data> {
    access(&state, |_, conn| report_query(conn, &filter))
}

#[derive(Serialize)]
pub(crate) struct SourceLine {
    id: String,
    url: String,
    date: Option<String>,
    value: Option<String>,
}
#[derive(Serialize)]
pub(crate) struct SourcePage {
    rows: Vec<SourceLine>,
    more: bool,
}

fn originals(conn: &Connection, filter: &Filter, label: &str, page: u32) -> Result<SourcePage> {
    if label.chars().count() > 500 || label.contains('\0') {
        return Err("统计分组名称无效。".into());
    }
    let Parts {
        report,
        table,
        date_key,
        measurement,
        scale,
        label: expression,
        period,
        ..
    } = report_parts(conn, filter)?;
    let date = date_key.unwrap_or("NULL");
    let sql=format!("SELECT p.id,{date},{measurement} FROM {table} WHERE p.deleted_at IS NULL {period}
        AND COALESCE(NULLIF({expression},''),'未填写')=?3 ORDER BY {date} DESC,p.id LIMIT 31 OFFSET ?4");
    let mut stmt = conn.prepare_cached(&sql).map_err(error)?;
    let rows = stmt
        .query_map(
            params![filter.from, filter.to, label, page.min(10000) * 30],
            |r| {
                let id: String = r.get(0)?;
                let url = match report.key {
                    "residents" | "households" => format!("/{}?record={id}", report.key),
                    other => {
                        let table = match other {
                            "civil" => "civil_affairs_cases",
                            "party" => "party_profiles",
                            "women" => "women_service_records",
                            "voters" => "voter_registrations",
                            "land" => "land_parcels",
                            "funds" => "collective_fund_records",
                            "collections" => "collection_records",
                            "governance" => "governance_events",
                            "public" => "public_records",
                            _ => unreachable!(),
                        };
                        crate::specialty::archive_route(table, &id)
                            .map(|p| p.1)
                            .unwrap_or_default()
                    }
                };
                let raw = r.get::<_, i64>(2)?;
                Ok(SourceLine {
                    id,
                    url,
                    date: r.get(1)?,
                    value: (scale > 0).then(|| fixed(i128::from(raw), scale)),
                })
            },
        )
        .map_err(error)?;
    let mut rows = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
    let more = rows.len() > 30;
    rows.truncate(30);
    Ok(SourcePage { rows, more })
}

#[tauri::command]
pub(crate) fn office_statistics_records(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
    label: String,
    page: u32,
) -> Result<SourcePage> {
    access(&state, |_, conn| originals(conn, &filter, &label, page))
}

#[tauri::command]
pub(crate) fn office_statistics_export(
    state: tauri::State<'_, DatabaseState>,
    filter: Filter,
) -> Result<String> {
    access(&state, |_, conn| {
        let data = report_query(conn, &filter)?;
        let mut columns = vec![data.heading, "记录数"];
        columns.extend(data.measure);
        let rows = data.rows.into_iter().map(|r| {
            let mut cells = vec![r.label, r.count.to_string()];
            cells.extend(r.value);
            cells
        });
        let file = crate::specialty::transfer::workbook(data.title, &columns, &[1, 2], rows)?;
        audit(conn, "reports", "export_workbook", "report", None)?;
        Ok(file)
    })
}
