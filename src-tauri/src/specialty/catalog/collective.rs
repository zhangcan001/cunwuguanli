use super::*;

const LAND: Choices = &[
    ("active", "在册"),
    ("pending", "待核实"),
    ("inactive", "停用"),
];
const CONTRACT: Choices = &[
    ("draft", "草拟中"),
    ("active", "履行中"),
    ("completed", "已履行"),
    ("closed", "已终止"),
];
const LAND_CONTRACT: Choices = &[
    ("contract", "承包"),
    ("transfer", "流转"),
    ("lease", "租赁"),
    ("other", "其他"),
];
const FUND: Choices = &[("income", "收入"), ("expense", "支出")];
const PROJECT: Choices = &[
    ("planned", "待开工"),
    ("active", "在建"),
    ("completed", "已完工"),
    ("accepted", "已验收"),
    ("suspended", "暂停"),
];
const MEETING: Choices = &[
    ("planned", "待召开"),
    ("completed", "已召开"),
    ("cancelled", "已取消"),
];
const PUBLIC: Choices = &[
    ("draft", "草拟中"),
    ("published", "已公开"),
    ("withdrawn", "已撤回"),
];

pub(super) const TABLES: &[Table] = &[
    table!(
        land_parcels,
        "land",
        "地块档案",
        [parcel_no, name, location, land_type, area_milli_m2, status],
        Some("status"),
        None,
        true,
        fields! {
            parcel_no:"地块编号"=>Text,true; name:"地块名称"=>Text,true; location:"地块位置"=>Text,true;
            land_type:"土地类型"=>Text,true; area_milli_m2:"面积（㎡）"=>Measure,true;
            status:"地块状态"=>Choice(LAND),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        land_contracts,
        "land",
        "承包流转与租赁",
        [
            contract_no,
            parcel_id,
            contract_type,
            resident_id,
            household_id,
            start_date,
            end_date,
            amount_cents,
            status
        ],
        Some("status"),
        Some("end_date"),
        true,
        fields! {
            contract_no:"合同编号"=>Text,true; parcel_id:"所属地块"=>Link("land_parcels"),true;
            contract_type:"合同类型"=>Choice(LAND_CONTRACT),true; resident_id:"个人档案"=>Link("residents");
            household_id:"家庭档案"=>Link("households"); counterparty:"合同对方补充信息"=>Text;
            start_date:"合同开始"=>Date,true; end_date:"合同截止"=>Date; amount_cents:"合同金额（元）"=>Money;
            status:"合同状态"=>Choice(CONTRACT),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        homestead_records,
        "land",
        "宅基地",
        [
            homestead_no,
            resident_id,
            household_id,
            location,
            area_milli_m2,
            approval_date,
            status
        ],
        Some("status"),
        Some("approval_date"),
        true,
        fields! {
            homestead_no:"宅基地编号"=>Text,true; resident_id:"个人档案"=>Link("residents");
            household_id:"家庭档案"=>Link("households"); location:"宅基地位置"=>Text,true;
            area_milli_m2:"面积（㎡）"=>Measure,true; approval_date:"批准日期"=>Date;
            status:"宅基地状态"=>Choice(LAND),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        collective_fund_records,
        "collective",
        "资金收支",
        [
            record_date,
            direction,
            category,
            summary,
            voucher_no,
            amount_cents,
            handled_by_resident_id,
            external_handler
        ],
        Some("direction"),
        Some("record_date"),
        true,
        fields! {
            record_date:"发生日期"=>Date,true; direction:"收支方向"=>Choice(FUND),true; category:"收支类别"=>Text,true;
            amount_cents:"金额（元）"=>Money,true; summary:"收支摘要"=>Text,true; voucher_no:"凭证号"=>Text;
            handled_by_resident_id:"经办人档案"=>Link("residents"); external_handler:"外部经办人"=>Text; remarks:"备注"=>Notes
        }
    ),
    table!(
        collective_assets,
        "collective",
        "集体资产",
        [
            asset_no,
            name,
            asset_type,
            original_value_cents,
            location,
            status
        ],
        Some("status"),
        Some("purchase_date"),
        true,
        fields! {
            asset_no:"资产编号"=>Text,true; name:"资产名称"=>Text,true; asset_type:"资产类型"=>Text,true;
            purchase_date:"购置日期"=>Date; original_value_cents:"资产原值（元）"=>Money; location:"资产位置"=>Text;
            status:"资产状态"=>Choice(LAND),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        collective_resources,
        "collective",
        "集体资源",
        [
            resource_no,
            name,
            resource_type,
            location,
            area_milli_m2,
            quantity_milli,
            quantity_unit,
            status
        ],
        Some("status"),
        None,
        true,
        fields! {
            resource_no:"资源编号"=>Text,true; name:"资源名称"=>Text,true; resource_type:"资源类型"=>Text,true;
            location:"资源位置"=>Text; area_milli_m2:"面积（㎡）"=>Measure; quantity_milli:"数量"=>Measure;
            quantity_unit:"数量单位"=>Text; status:"资源状态"=>Choice(LAND),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        collective_contracts,
        "collective",
        "三资合同",
        [
            contract_no,
            name,
            contract_type,
            counterparty,
            amount_cents,
            start_date,
            end_date,
            status
        ],
        Some("status"),
        Some("end_date"),
        true,
        fields! {
            contract_no:"合同编号"=>Text,true; name:"合同名称"=>Text,true; contract_type:"合同类型"=>Text,true;
            counterparty:"合同对方"=>Text,true; amount_cents:"合同金额（元）"=>Money;
            start_date:"合同开始"=>Date,true; end_date:"合同截止"=>Date;
            status:"合同状态"=>Choice(CONTRACT),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        collective_contract_links,
        "collective",
        "合同资产与资源关联",
        [contract_id, asset_id, resource_id],
        None,
        None,
        false,
        fields! {
            contract_id:"三资合同"=>Link("collective_contracts"),true;
            asset_id:"关联资产"=>Link("collective_assets"); resource_id:"关联资源"=>Link("collective_resources")
        }
    ),
    table!(
        governance_events,
        "governance",
        "事件和问题",
        [
            event_no,
            title,
            event_type,
            area_id,
            event_date,
            responsible_resident_id,
            external_handler,
            status
        ],
        Some("status"),
        Some("event_date"),
        true,
        fields! {
            event_no:"事件编号"=>Text,true; title:"事件标题"=>Text,true; event_type:"事件类别"=>Text,true;
            area_id:"责任区域"=>Link("governance_areas"); event_date:"受理日期"=>Date,true; location:"事发位置"=>Text;
            description:"事件说明"=>Private; responsible_resident_id:"办理人档案"=>Link("residents"); external_handler:"外部办理人"=>Text;
            status:"办理状态"=>Choice(FLOW),true
        }
    ),
    table!(
        governance_event_updates,
        "governance",
        "事件处理历史",
        [event_id, update_date, action_code],
        None,
        Some("update_date"),
        false,
        fields! {
            event_id:"关联事件"=>Link("governance_events"),true; update_date:"处理日期"=>Date,true;
            action_code:"处理环节"=>Text,true; content:"处理记录"=>Private,true; result:"处理结果"=>Private
        }
    ),
    table!(
        visit_records,
        "governance",
        "走访记录",
        [
            resident_id,
            household_id,
            visit_date,
            visitor_resident_id,
            external_visitor
        ],
        None,
        Some("visit_date"),
        true,
        fields! {
            resident_id:"个人档案"=>Link("residents"); household_id:"家庭档案"=>Link("households");
            visit_date:"走访日期"=>Date,true; visitor_resident_id:"走访人档案"=>Link("residents"); external_visitor:"外部走访人"=>Text;
            content:"走访内容"=>Private,true; result:"走访结果"=>Private
        }
    ),
    table!(
        mediation_cases,
        "governance",
        "纠纷调解及回访",
        [
            case_no,
            case_type,
            governance_event_id,
            case_date,
            follow_up_date,
            status
        ],
        Some("status"),
        Some("case_date"),
        true,
        fields! {
            case_no:"调解编号"=>Text,true; governance_event_id:"来源事件"=>Link("governance_events");
            case_type:"纠纷类别"=>Text,true; case_date:"受理日期"=>Date,true; description:"纠纷说明"=>Private,true;
            result:"调解结论"=>Private; follow_up_date:"计划回访日期"=>Date; status:"调解状态"=>Choice(FLOW),true; remarks:"备注"=>Private
        }
    ),
    table!(
        mediation_participants,
        "governance",
        "调解参与人",
        [case_id, resident_id, external_name, role_code],
        None,
        None,
        false,
        fields! {
            case_id:"调解案件"=>Link("mediation_cases"),true; resident_id:"个人档案"=>Link("residents"); external_name:"外部参与人"=>Text;
            role_code:"参与角色"=>Text,true; remarks:"备注"=>Private
        }
    ),
    table!(
        mediation_actions,
        "governance",
        "调解过程与回访记录",
        [case_id, action_date, action_type],
        None,
        Some("action_date"),
        false,
        fields! {
            case_id:"调解案件"=>Link("mediation_cases"),true; action_date:"处理日期"=>Date,true;
            action_type:"调解或回访类型"=>Text,true; description:"过程记录"=>Private,true; result:"办理结果"=>Private
        }
    ),
    table!(
        governance_areas,
        "governance",
        "责任区域",
        [
            area_no,
            name,
            responsible_resident_id,
            external_contact_name,
            status
        ],
        Some("status"),
        None,
        false,
        fields! {
            area_no:"区域编号"=>Text,true; name:"区域名称"=>Text,true; description:"责任范围"=>Notes;
            responsible_resident_id:"责任人档案"=>Link("residents"); external_contact_name:"外部联系人"=>Text;
            status:"区域状态"=>Choice(LAND),true
        }
    ),
    table!(
        engineering_projects,
        "projects",
        "工程档案",
        [
            project_no,
            name,
            location,
            budget_cents,
            contractor,
            planned_end,
            actual_end,
            status
        ],
        Some("status"),
        Some("planned_start"),
        true,
        fields! {
            project_no:"项目编号"=>Text,true; name:"项目名称"=>Text,true; location:"建设地点"=>Text,true;
            construction_content:"建设内容"=>Notes,true; budget_cents:"预算（元）"=>Money; contractor:"施工单位"=>Text;
            planned_start:"计划开工"=>Date; planned_end:"计划完工"=>Date; actual_start:"实际开工"=>Date; actual_end:"实际完工"=>Date;
            status:"工程状态"=>Choice(PROJECT),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        meeting_records,
        "meetings",
        "会议记录",
        [
            meeting_no,
            name,
            meeting_type,
            meeting_date,
            location,
            status
        ],
        Some("status"),
        Some("meeting_date"),
        true,
        fields! {
            meeting_no:"会议编号"=>Text,true; name:"会议名称"=>Text,true; meeting_type:"会议类型"=>Text,true;
            meeting_date:"会议日期"=>Date,true; location:"会议地点"=>Text; attendee_notes:"参会情况备注"=>Notes;
            agenda:"会议议题"=>Notes,true; content:"会议内容"=>Notes; conclusion:"会议结论"=>Notes;
            status:"会议状态"=>Choice(MEETING),true; remarks:"备注"=>Notes
        }
    ),
    table!(
        meeting_participants,
        "meetings",
        "参会人员",
        [meeting_id, resident_id, role_code],
        None,
        None,
        false,
        fields! {
            meeting_id:"所属会议"=>Link("meeting_records"),true; resident_id:"个人档案"=>Link("residents"),true;
            role_code:"参会角色"=>Text; remarks:"备注"=>Notes
        }
    ),
    table!(
        public_records,
        "meetings",
        "村务公开",
        [public_no, title, category, meeting_id, public_date, status],
        Some("status"),
        Some("public_date"),
        true,
        fields! {
            public_no:"公开编号"=>Text,true; title:"公开标题"=>Text,true; category:"公开类别"=>Text,true;
            meeting_id:"来源会议"=>Link("meeting_records"); public_date:"公开日期"=>Date; content:"公开内容"=>Notes,true;
            status:"公开状态"=>Choice(PUBLIC),true; remarks:"备注"=>Notes
        }
    ),
];
