use super::Result;

pub(super) type Choices = &'static [(&'static str, &'static str)];

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    Notes,
    Private,
    Date,
    Year,
    Month,
    Money,
    Measure,
    Choice(Choices),
    Link(&'static str),
    Category,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Notes | Self::Private => "notes",
            Self::Date => "date",
            Self::Year => "year",
            Self::Month => "month",
            Self::Money => "money",
            Self::Measure => "measure",
            Self::Choice(_) => "select",
            Self::Link(_) => "link",
            Self::Category => "category",
        }
    }

    pub fn precision(self) -> Option<(i64, usize)> {
        match self {
            Self::Money => Some((100, 2)),
            Self::Measure => Some((1000, 3)),
            _ => None,
        }
    }

    pub fn choices(self) -> Choices {
        match self {
            Self::Choice(choices) => choices,
            _ => &[],
        }
    }
}

pub(super) struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub required: bool,
}

pub(super) struct Table {
    pub key: &'static str,
    pub module: &'static str,
    pub label: &'static str,
    pub fields: &'static [Field],
    pub columns: &'static [&'static str],
    pub status: Option<&'static str>,
    pub date: Option<&'static str>,
    pub attachment: bool,
}

impl Table {
    pub(super) fn restorable(&self) -> bool {
        matches!(
            self.key,
            "voter_registrations" | "party_profiles" | "meeting_participants"
        )
    }

    pub fn field(&self, key: &str) -> Option<&'static Field> {
        self.fields.iter().find(|field| field.key == key)
    }

    pub fn fixed_field(&self, field: &str) -> bool {
        self.is_contract_link()
            || matches!(
                (self.key, field),
                (
                    "collection_records",
                    "project_id" | "resident_id" | "household_id"
                ) | ("voter_registrations", "batch_id" | "resident_id")
                    | ("party_profiles", "resident_id")
                    | ("party_fee_records", "resident_id" | "year" | "month")
            )
    }

    pub fn is_contract_link(&self) -> bool {
        self.key == "collective_contract_links"
    }

    pub fn category_filter(&self) -> Option<&'static Field> {
        (self.key == "collective_fund_records")
            .then(|| self.field("category"))
            .flatten()
    }
}

const FLOW: Choices = &[
    ("pending", "待办理"),
    ("active", "进行中"),
    ("completed", "已完成"),
    ("closed", "已关闭"),
];
const CASE: Choices = &[
    ("pending", "待认定"),
    ("active", "有效"),
    ("suspended", "暂停"),
    ("closed", "已结束"),
];
const BRANCH: Choices = &[("active", "正常"), ("inactive", "停用")];
const PARTY: Choices = &[
    ("probation", "预备党员"),
    ("active", "正式党员"),
    ("transferred", "已转出"),
    ("inactive", "其他"),
];
const TERM: Choices = &[("active", "在任"), ("ended", "任期结束")];
const ELECTION: Choices = &[
    ("planned", "筹备中"),
    ("open", "登记中"),
    ("closed", "已结束"),
];
const QUALIFICATION: Choices = &[
    ("pending", "待核实"),
    ("eligible", "具备资格"),
    ("ineligible", "不具备资格"),
];
const REGISTRATION: Choices = &[
    ("pending", "待登记"),
    ("registered", "已登记"),
    ("withdrawn", "已撤销"),
];
const PARTICIPATION: Choices = &[
    ("attended", "已参加"),
    ("absent", "未参加"),
    ("excused", "请假"),
];
const PAYMENT: Choices = &[
    ("paid", "已缴清"),
    ("partial", "部分缴纳"),
    ("unpaid", "未缴"),
];
const SUBJECT: Choices = &[("resident", "个人"), ("household", "家庭")];
const REVIEW: Choices = &[("review", "资格核实"), ("objection", "异议处理")];

macro_rules! fields {
    ($( $key:ident : $label:literal => $kind:expr $(, $required:tt)? );+ $(;)?) => {
        &[$(Field { key: stringify!($key),label: $label,kind: $kind,required: fields!(@required $($required)?) }),+]
    };
    (@required true) => {true};
    (@required) => {false};
}

macro_rules! table {
    ($key:ident, $module:literal, $label:literal, [$($column:ident),+], $status:expr, $date:expr, $attach:literal,
        $fields:expr) => {
        Table {key:stringify!($key),module:$module,label:$label,fields:$fields,
            columns:&[$(stringify!($column)),+],status:$status,date:$date,attachment:$attach}
    };
}

use Kind::*;

pub(super) const TABLES: &[Table] = &[
    table!(
        civil_affairs_cases,
        "civil-affairs",
        "对象档案",
        [
            resident_id,
            household_id,
            case_category,
            policy_name,
            recognition_date,
            valid_until,
            status
        ],
        Some("status"),
        Some("recognition_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"); household_id:"家庭档案"=>Link("households");
            case_category:"对象类别"=>Category,true; policy_name:"政策或项目"=>Text,true;
            application_date:"申请日期"=>Date; recognition_date:"认定日期"=>Date;
            valid_from:"有效期开始"=>Date; valid_until:"有效期截止"=>Date; next_review_date:"下次复核日期"=>Date;
            status:"认定状态"=>Choice(CASE),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        civil_affairs_reviews,
        "civil-affairs",
        "复核记录",
        [case_id, review_date, result_code],
        None,
        Some("review_date"),
        true,
        fields! {
            case_id:"民政对象"=>Link("civil_affairs_cases"),true; review_date:"复核日期"=>Date,true;
            result_code:"复核结果"=>Text,true; description:"复核说明"=>Notes
        }
    ),
    table!(
        civil_affairs_support_records,
        "civil-affairs",
        "帮扶补助",
        [case_id, support_type, support_date, amount_cents],
        None,
        Some("support_date"),
        true,
        fields! {
            case_id:"民政对象"=>Link("civil_affairs_cases"),true; support_type:"帮扶类型"=>Text,true;
            amount_cents:"补助金额（元）"=>Money; support_date:"帮扶日期"=>Date,true; description:"帮扶说明"=>Notes
        }
    ),
    table!(
        party_profiles,
        "party",
        "党员档案",
        [
            resident_id,
            party_no,
            branch_id,
            joined_date,
            confirmed_date,
            status
        ],
        Some("status"),
        Some("joined_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"),true; party_no:"党员编号"=>Text; branch_id:"所属支部"=>Link("party_branches");
            joined_date:"入党日期"=>Date; confirmed_date:"转正日期"=>Date; status:"组织状态"=>Choice(PARTY),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        party_branches,
        "party",
        "党组织与支部",
        [branch_no, name, parent_branch_id, status],
        Some("status"),
        None,
        false,
        fields! {
            branch_no:"支部编号"=>Text,true; name:"支部名称"=>Text,true; parent_branch_id:"上级支部"=>Link("party_branches");
            status:"支部状态"=>Choice(BRANCH),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        party_fee_records,
        "party",
        "党费记录",
        [resident_id, year, month, due_cents, paid_cents, status],
        Some("status"),
        Some("payment_date"),
        false,
        fields! {
            resident_id:"个人档案"=>Link("residents"),true; year:"年度"=>Year,true; month:"月份"=>Month,true;
            due_cents:"应缴（元）"=>Money,true; paid_cents:"实缴（元）"=>Money; payment_date:"缴费日期"=>Date; remarks:"备注"=>Notes
        }
    ),
    table!(
        party_activities,
        "party",
        "党建活动",
        [name, activity_type, activity_date, location],
        None,
        Some("activity_date"),
        true,
        fields! {
            name:"活动名称"=>Text,true; activity_type:"活动类型"=>Text,true; activity_date:"活动日期"=>Date,true;
            location:"活动地点"=>Text; content:"活动内容"=>Notes; summary:"活动总结"=>Notes; remarks:"备注"=>Notes
        }
    ),
    table!(
        party_activity_members,
        "party",
        "党建活动参与",
        [activity_id, resident_id, participation_status],
        Some("participation_status"),
        None,
        false,
        fields! {
            activity_id:"党建活动"=>Link("party_activities"),true; resident_id:"个人档案"=>Link("residents"),true;
            participation_status:"参与状态"=>Choice(PARTICIPATION),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        women_org_members,
        "women",
        "成员与任期",
        [resident_id, position_code, term_start, term_end, status],
        Some("status"),
        Some("term_start"),
        false,
        fields! {
            resident_id:"个人档案"=>Link("residents"),true; position_code:"职务"=>Text,true; term_start:"任期开始"=>Date,true;
            term_end:"任期结束"=>Date; status:"任期状态"=>Choice(TERM),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        women_service_records,
        "women",
        "关爱与服务",
        [
            resident_id,
            household_id,
            service_type,
            service_date,
            mediation_case_id,
            status
        ],
        Some("status"),
        Some("service_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"); household_id:"家庭档案"=>Link("households");
            service_type:"服务类别"=>Text,true; service_date:"服务日期"=>Date,true; mediation_case_id:"关联治理调解"=>Link("mediation_cases");
            status:"服务状态"=>Choice(FLOW),true; description:"必要办理说明"=>Private
        }
    ),
    table!(
        women_activities,
        "women",
        "妇联活动",
        [name, activity_type, activity_date, location],
        None,
        Some("activity_date"),
        true,
        fields! {
            name:"活动名称"=>Text,true; activity_type:"活动类型"=>Text,true; activity_date:"活动日期"=>Date,true;
            location:"活动地点"=>Text; content:"活动内容"=>Notes; summary:"活动总结"=>Notes; remarks:"备注"=>Notes
        }
    ),
    table!(
        women_activity_members,
        "women",
        "妇联活动参与",
        [activity_id, resident_id, participation_status],
        Some("participation_status"),
        None,
        false,
        fields! {
            activity_id:"妇联活动"=>Link("women_activities"),true; resident_id:"个人档案"=>Link("residents"),true;
            participation_status:"参与状态"=>Choice(PARTICIPATION),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        election_batches,
        "voters",
        "选举届次",
        [batch_no, name, election_type, election_date, status],
        Some("status"),
        Some("election_date"),
        false,
        fields! {
            batch_no:"届次编号"=>Text,true; name:"选举届次"=>Text,true; election_type:"选举类型"=>Text,true;
            start_date:"登记开始"=>Date; end_date:"登记截止"=>Date; election_date:"选举日期"=>Date;
            status:"届次状态"=>Choice(ELECTION),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        voter_registrations,
        "voters",
        "选民登记",
        [
            batch_id,
            resident_id,
            qualification_status,
            registration_status,
            registration_date
        ],
        Some("registration_status"),
        Some("registration_date"),
        false,
        fields! {
            batch_id:"所属届次"=>Link("election_batches"),true; resident_id:"个人档案"=>Link("residents"),true;
            qualification_status:"资格状态"=>Choice(QUALIFICATION),true; registration_status:"登记状态"=>Choice(REGISTRATION),true;
            registration_date:"登记日期"=>Date; remarks:"备注"=>Notes
        }
    ),
    table!(
        voter_review_records,
        "voters",
        "异议与核实",
        [registration_id, review_type, review_date, result],
        Some("review_type"),
        Some("review_date"),
        true,
        fields! {
            registration_id:"选民登记"=>Link("voter_registrations"),true; review_type:"办理类型"=>Choice(REVIEW),true;
            review_date:"办理日期"=>Date,true; description:"异议或核实内容"=>Private,true; result:"办理结果"=>Text
        }
    ),
    table!(
        family_service_records,
        "family-health",
        "计生服务",
        [
            resident_id,
            household_id,
            service_type,
            service_date,
            status
        ],
        Some("status"),
        Some("service_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"); household_id:"家庭档案"=>Link("households");
            service_type:"服务类别"=>Text,true; service_date:"服务日期"=>Date,true; status:"服务状态"=>Choice(FLOW),true;
            description:"必要办理说明"=>Private
        }
    ),
    table!(
        health_service_records,
        "family-health",
        "卫生服务",
        [
            resident_id,
            service_type,
            service_date,
            service_provider,
            next_visit_date,
            status
        ],
        Some("status"),
        Some("service_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"),true; service_type:"服务类别"=>Text,true; service_date:"服务日期"=>Date,true;
            service_provider:"服务单位"=>Text; result:"村级服务结果"=>Private; next_visit_date:"下次随访"=>Date;
            status:"服务状态"=>Choice(FLOW),true; remarks:"必要办理说明"=>Private
        }
    ),
    table!(
        collection_projects,
        "collections",
        "年度收缴项目",
        [
            year,
            name,
            subject_type,
            standard_cents,
            start_date,
            end_date,
            status
        ],
        Some("status"),
        Some("start_date"),
        false,
        fields! {
            name:"项目名称"=>Text,true; year:"年度"=>Year,true; subject_type:"主体类型"=>Choice(SUBJECT),true;
            standard_cents:"默认应缴（元）"=>Money,true; start_date:"开始日期"=>Date; end_date:"截止日期"=>Date;
            status:"项目状态"=>Choice(FLOW),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        collection_records,
        "collections",
        "缴费与欠缴",
        [
            project_id,
            resident_id,
            household_id,
            due_cents,
            paid_cents,
            unpaid_cents,
            payment_status,
            receipt_no
        ],
        Some("payment_status"),
        Some("payment_date"),
        true,
        fields! {
            project_id:"收缴项目"=>Link("collection_projects"),true; resident_id:"个人档案"=>Link("residents");
            household_id:"家庭档案"=>Link("households"); due_cents:"应缴（元）"=>Money; paid_cents:"实缴（元）"=>Money;
            payment_date:"缴费日期"=>Date; receipt_no:"收据号"=>Text; remarks:"备注"=>Notes
        }
    ),
];

mod collective;

pub(super) fn tables() -> impl Iterator<Item = &'static Table> {
    TABLES.iter().chain(collective::TABLES)
}

pub(super) fn find(key: &str) -> Result<&'static Table> {
    tables()
        .find(|table| table.key == key)
        .ok_or_else(|| "专项业务类型无效。".into())
}

pub(super) const STATUS: Field = Field {
    key: "status",
    label: "缴费状态",
    kind: Choice(PAYMENT),
    required: false,
};
pub(super) const PAYMENT_STATUS: Field = Field {
    key: "payment_status",
    label: "缴费状态",
    kind: Choice(PAYMENT),
    required: false,
};
pub(super) const UNPAID: Field = Field {
    key: "unpaid_cents",
    label: "欠缴（元）",
    kind: Money,
    required: false,
};

pub(super) fn display_field(table: &Table, key: &str) -> Option<&'static Field> {
    table.field(key).or(match (table.key, key) {
        ("collection_records", "payment_status") => Some(&PAYMENT_STATUS),
        ("collection_records", "unpaid_cents") => Some(&UNPAID),
        ("party_fee_records", "status") => Some(&STATUS),
        _ => None,
    })
}

pub(super) struct LinkInfo {
    pub table: &'static str,
    pub code: &'static str,
    pub label: &'static str,
}

pub(super) fn link(table: &'static str) -> LinkInfo {
    let (code,label) = match table {
        "residents" => ("archive_no","r.name"),
        "households" => ("household_no","r.household_name"),
        "party_branches" => ("branch_no","r.name"),
        "election_batches" => ("batch_no","r.name"),
        "civil_affairs_cases" => ("id","r.policy_name || ' / ' || COALESCE((SELECT name FROM residents WHERE id=r.resident_id),(SELECT household_name FROM households WHERE id=r.household_id),'')"),
        "collection_projects" => ("id","r.year || ' 年 · ' || r.name || CASE r.subject_type WHEN 'resident' THEN '（个人）' ELSE '（家庭）' END"),
        "party_activities" | "women_activities" => ("id","r.name || ' · ' || r.activity_date"),
        "voter_registrations" => ("id","(SELECT name FROM election_batches WHERE id=r.batch_id) || ' / ' || (SELECT name FROM residents WHERE id=r.resident_id)"),
        "mediation_cases" => ("case_no","r.case_no || ' · ' || r.case_type || ' · ' || r.case_date"),
        "land_parcels" => ("parcel_no","r.name"),
        "collective_assets" => ("asset_no","r.name"),
        "collective_resources" => ("resource_no","r.name"),
        "collective_contracts" => ("contract_no","r.name"),
        "governance_areas" => ("area_no","r.name"),
        "governance_events" => ("event_no","r.title"),
        "meeting_records" => ("meeting_no","r.name"),
        _ => unreachable!("link must be defined in the specialty catalog"),
    };
    LinkInfo { table, code, label }
}
