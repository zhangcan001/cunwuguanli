-- 民政对象与认定
CREATE TABLE civil_affairs_cases (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    case_category TEXT NOT NULL CHECK (length(trim(case_category)) > 0), -- 对象类别代码
    policy_name TEXT NOT NULL CHECK (length(trim(policy_name)) > 0), -- 政策或项目名称
    application_date TEXT CHECK (date(application_date,'+0 days') IS application_date), -- 申请日期
    recognition_date TEXT CHECK (date(recognition_date,'+0 days') IS recognition_date), -- 认定日期
    valid_from TEXT CHECK (date(valid_from,'+0 days') IS valid_from), -- 有效期起日
    valid_until TEXT CHECK (date(valid_until,'+0 days') IS valid_until), -- 有效期止日
    next_review_date TEXT CHECK (date(next_review_date,'+0 days') IS next_review_date), -- 计划复核日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL)),
    CHECK (application_date IS NULL OR recognition_date IS NULL OR recognition_date >= application_date),
    CHECK (valid_from IS NULL OR valid_until IS NULL OR valid_until >= valid_from)
) STRICT;
CREATE INDEX idx_civil_affairs_cases_resident_id_deleted_at ON civil_affairs_cases(resident_id, deleted_at);
CREATE INDEX idx_civil_affairs_cases_household_id_deleted_at ON civil_affairs_cases(household_id, deleted_at);
CREATE INDEX idx_civil_affairs_cases_case_category_status ON civil_affairs_cases(case_category, status);
CREATE INDEX idx_civil_affairs_cases_status_next_review_date ON civil_affairs_cases(status, next_review_date);
CREATE INDEX idx_civil_affairs_cases_recognition_date ON civil_affairs_cases(recognition_date);
CREATE INDEX idx_civil_affairs_cases_source_import_batch_id ON civil_affairs_cases(source_import_batch_id);

-- 民政认定复核
CREATE TABLE civil_affairs_reviews (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    case_id TEXT NOT NULL REFERENCES civil_affairs_cases(id) ON DELETE RESTRICT, -- 民政对象记录
    review_date TEXT NOT NULL CHECK (date(review_date,'+0 days') IS review_date), -- 复核日期
    result_code TEXT NOT NULL CHECK (length(trim(result_code)) > 0), -- 复核结果代码
    description TEXT, -- 复核说明
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_civil_affairs_reviews_case_id_review_date ON civil_affairs_reviews(case_id, review_date);
CREATE INDEX idx_civil_affairs_reviews_review_date ON civil_affairs_reviews(review_date);
CREATE INDEX idx_civil_affairs_reviews_source_import_batch_id ON civil_affairs_reviews(source_import_batch_id);

-- 民政补助与帮扶
CREATE TABLE civil_affairs_support_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    case_id TEXT NOT NULL REFERENCES civil_affairs_cases(id) ON DELETE RESTRICT, -- 民政对象记录
    support_type TEXT NOT NULL CHECK (length(trim(support_type)) > 0), -- 帮扶类别代码
    amount_cents INTEGER CHECK (amount_cents >= 0), -- 帮扶金额，分；非货币帮扶可空
    support_date TEXT NOT NULL CHECK (date(support_date,'+0 days') IS support_date), -- 发生日期
    description TEXT, -- 帮扶说明
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_civil_affairs_support_records_case_id_support_date ON civil_affairs_support_records(case_id, support_date);
CREATE INDEX idx_civil_affairs_support_records_support_type_support_date ON civil_affairs_support_records(support_type, support_date);
CREATE INDEX idx_civil_affairs_support_records_support_date ON civil_affairs_support_records(support_date);
CREATE INDEX idx_civil_affairs_support_records_source_import_batch_id ON civil_affairs_support_records(source_import_batch_id);

-- 党组织和支部
CREATE TABLE party_branches (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    branch_no TEXT NOT NULL UNIQUE CHECK (length(trim(branch_no)) > 0), -- 组织编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 组织名称
    parent_branch_id TEXT REFERENCES party_branches(id) ON DELETE RESTRICT, -- 所属上级组织
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (parent_branch_id IS NULL OR parent_branch_id <> id)
) STRICT;
CREATE INDEX idx_party_branches_status ON party_branches(status);
CREATE INDEX idx_party_branches_parent_branch_id ON party_branches(parent_branch_id);
CREATE INDEX idx_party_branches_source_import_batch_id ON party_branches(source_import_batch_id);

-- 党员档案与组织状态
CREATE TABLE party_profiles (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 党员个人
    party_no TEXT UNIQUE CHECK (party_no IS NULL OR length(trim(party_no)) > 0), -- 党内编号，可空且唯一
    branch_id TEXT REFERENCES party_branches(id) ON DELETE RESTRICT, -- 所在支部
    joined_date TEXT CHECK (date(joined_date,'+0 days') IS joined_date), -- 入党日期
    confirmed_date TEXT CHECK (date(confirmed_date,'+0 days') IS confirmed_date), -- 转正日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (resident_id),
    CHECK (joined_date IS NULL OR confirmed_date IS NULL OR confirmed_date >= joined_date)
) STRICT;
CREATE INDEX idx_party_profiles_branch_id_status ON party_profiles(branch_id, status);
CREATE INDEX idx_party_profiles_status_joined_date ON party_profiles(status, joined_date);
CREATE INDEX idx_party_profiles_source_import_batch_id ON party_profiles(source_import_batch_id);

-- 党费月度应缴与实缴
CREATE TABLE party_fee_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 缴费人员
    year INTEGER NOT NULL CHECK (year >= 1900 AND year <= 9999), -- 年度
    month INTEGER NOT NULL CHECK (month >= 1 AND month <= 12), -- 月份
    due_cents INTEGER NOT NULL CHECK (due_cents >= 0), -- 应缴，分
    paid_cents INTEGER NOT NULL DEFAULT 0 CHECK (paid_cents >= 0), -- 实缴，分
    payment_date TEXT CHECK (date(payment_date,'+0 days') IS payment_date), -- 缴费日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE UNIQUE INDEX idx_party_fee_records_resident_id_year_month ON party_fee_records(resident_id, year, month) WHERE deleted_at IS NULL;
CREATE INDEX idx_party_fee_records_year_month_status ON party_fee_records(year, month, status);
CREATE INDEX idx_party_fee_records_resident_id ON party_fee_records(resident_id);
CREATE INDEX idx_party_fee_records_source_import_batch_id ON party_fee_records(source_import_batch_id);

-- 党建活动
CREATE TABLE party_activities (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 活动名称
    activity_type TEXT NOT NULL CHECK (length(trim(activity_type)) > 0), -- 活动类别代码
    activity_date TEXT NOT NULL CHECK (date(activity_date,'+0 days') IS activity_date), -- 活动日期
    location TEXT, -- 活动地点
    content TEXT, -- 活动内容
    summary TEXT, -- 活动总结
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_party_activities_activity_type_activity_date ON party_activities(activity_type, activity_date);
CREATE INDEX idx_party_activities_activity_date ON party_activities(activity_date);
CREATE INDEX idx_party_activities_source_import_batch_id ON party_activities(source_import_batch_id);

-- 党建活动参与
CREATE TABLE party_activity_members (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    activity_id TEXT NOT NULL REFERENCES party_activities(id) ON DELETE RESTRICT, -- 所属活动
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 参加人员
    participation_status TEXT NOT NULL CHECK (length(trim(participation_status)) > 0), -- 参与状态代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (activity_id, resident_id)
) STRICT;
CREATE INDEX idx_party_activity_members_resident_id ON party_activity_members(resident_id);
CREATE INDEX idx_party_activity_members_source_import_batch_id ON party_activity_members(source_import_batch_id);

-- 妇联成员与职务任期
CREATE TABLE women_org_members (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 任职人员
    position_code TEXT NOT NULL CHECK (length(trim(position_code)) > 0), -- 职务代码
    term_start TEXT NOT NULL CHECK (date(term_start,'+0 days') IS term_start), -- 任期开始
    term_end TEXT CHECK (date(term_end,'+0 days') IS term_end), -- 任期结束
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (term_start IS NULL OR term_end IS NULL OR term_end >= term_start),
    UNIQUE (resident_id, position_code, term_start)
) STRICT;
CREATE INDEX idx_women_org_members_status_term_start ON women_org_members(status, term_start);
CREATE INDEX idx_women_org_members_source_import_batch_id ON women_org_members(source_import_batch_id);

-- 村务事项可选责任区域
CREATE TABLE governance_areas (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    area_no TEXT NOT NULL UNIQUE CHECK (length(trim(area_no)) > 0), -- 责任区域编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 责任区域名称
    description TEXT, -- 范围说明，仅用于事项责任
    responsible_resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 档案内责任人
    external_contact_name TEXT, -- 档案外责任人姓名
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (responsible_resident_id IS NULL OR external_contact_name IS NULL)
) STRICT;
CREATE INDEX idx_governance_areas_status ON governance_areas(status);
CREATE INDEX idx_governance_areas_responsible_resident_id ON governance_areas(responsible_resident_id);
CREATE INDEX idx_governance_areas_source_import_batch_id ON governance_areas(source_import_batch_id);

-- 村务事件及问题事项
CREATE TABLE governance_events (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    event_no TEXT NOT NULL UNIQUE CHECK (length(trim(event_no)) > 0), -- 事项编号，归档后保留
    title TEXT NOT NULL CHECK (length(trim(title)) > 0), -- 事项标题
    event_type TEXT NOT NULL CHECK (length(trim(event_type)) > 0), -- 事项类型代码
    area_id TEXT REFERENCES governance_areas(id) ON DELETE RESTRICT, -- 责任区域，可空
    event_date TEXT NOT NULL CHECK (date(event_date,'+0 days') IS event_date), -- 受理或发生日期
    location TEXT, -- 地点
    description TEXT, -- 事件说明
    responsible_resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 档案内承办人
    external_handler TEXT, -- 档案外承办人
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (responsible_resident_id IS NULL OR external_handler IS NULL)
) STRICT;
CREATE INDEX idx_governance_events_status_event_date ON governance_events(status, event_date);
CREATE INDEX idx_governance_events_event_type_event_date ON governance_events(event_type, event_date);
CREATE INDEX idx_governance_events_event_date ON governance_events(event_date);
CREATE INDEX idx_governance_events_area_id ON governance_events(area_id);
CREATE INDEX idx_governance_events_responsible_resident_id ON governance_events(responsible_resident_id);
CREATE INDEX idx_governance_events_source_import_batch_id ON governance_events(source_import_batch_id);

-- 村务事项处理过程
CREATE TABLE governance_event_updates (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    event_id TEXT NOT NULL REFERENCES governance_events(id) ON DELETE RESTRICT, -- 事项
    update_date TEXT NOT NULL CHECK (date(update_date,'+0 days') IS update_date), -- 处理日期
    action_code TEXT NOT NULL CHECK (length(trim(action_code)) > 0), -- 处理环节或动作代码
    content TEXT NOT NULL CHECK (length(trim(content)) > 0), -- 处理内容
    result TEXT, -- 处理结论
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_governance_event_updates_event_id_update_date ON governance_event_updates(event_id, update_date);
CREATE INDEX idx_governance_event_updates_source_import_batch_id ON governance_event_updates(source_import_batch_id);

-- 矛盾纠纷和调解案件
CREATE TABLE mediation_cases (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    case_no TEXT NOT NULL UNIQUE CHECK (length(trim(case_no)) > 0), -- 案件编号，归档后保留
    governance_event_id TEXT REFERENCES governance_events(id) ON DELETE RESTRICT, -- 有来源时关联村务事项
    case_type TEXT NOT NULL CHECK (length(trim(case_type)) > 0), -- 案件类别代码
    case_date TEXT NOT NULL CHECK (date(case_date,'+0 days') IS case_date), -- 受理日期
    description TEXT NOT NULL CHECK (length(trim(description)) > 0), -- 纠纷描述
    result TEXT, -- 调解结论
    follow_up_date TEXT CHECK (date(follow_up_date,'+0 days') IS follow_up_date), -- 计划回访日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_mediation_cases_status_case_date ON mediation_cases(status, case_date);
CREATE INDEX idx_mediation_cases_case_type_case_date ON mediation_cases(case_type, case_date);
CREATE INDEX idx_mediation_cases_case_date ON mediation_cases(case_date);
CREATE INDEX idx_mediation_cases_follow_up_date ON mediation_cases(follow_up_date);
CREATE INDEX idx_mediation_cases_governance_event_id ON mediation_cases(governance_event_id);
CREATE INDEX idx_mediation_cases_source_import_batch_id ON mediation_cases(source_import_batch_id);

-- 调解参与人
CREATE TABLE mediation_participants (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    case_id TEXT NOT NULL REFERENCES mediation_cases(id) ON DELETE RESTRICT, -- 所属案件
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 档案内参与人员
    external_name TEXT, -- 档案外人员姓名
    role_code TEXT NOT NULL CHECK (length(trim(role_code)) > 0), -- 参与角色字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (external_name IS NULL))
) STRICT;
CREATE INDEX idx_mediation_participants_case_id ON mediation_participants(case_id);
CREATE INDEX idx_mediation_participants_resident_id ON mediation_participants(resident_id);
CREATE INDEX idx_mediation_participants_source_import_batch_id ON mediation_participants(source_import_batch_id);

-- 调解过程与回访
CREATE TABLE mediation_actions (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    case_id TEXT NOT NULL REFERENCES mediation_cases(id) ON DELETE RESTRICT, -- 所属案件
    action_date TEXT NOT NULL CHECK (date(action_date,'+0 days') IS action_date), -- 办理或回访日期
    action_type TEXT NOT NULL CHECK (length(trim(action_type)) > 0), -- 调解环节或回访代码
    description TEXT NOT NULL CHECK (length(trim(description)) > 0), -- 过程说明
    result TEXT, -- 结果
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_mediation_actions_case_id_action_date ON mediation_actions(case_id, action_date);
CREATE INDEX idx_mediation_actions_source_import_batch_id ON mediation_actions(source_import_batch_id);

-- 妇女儿童关爱、帮扶和服务
CREATE TABLE women_service_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    service_type TEXT NOT NULL CHECK (length(trim(service_type)) > 0), -- 服务类别代码
    service_date TEXT NOT NULL CHECK (date(service_date,'+0 days') IS service_date), -- 服务日期
    description TEXT, -- 服务说明
    mediation_case_id TEXT REFERENCES mediation_cases(id) ON DELETE RESTRICT, -- 关系纠纷事项关联既有调解案件
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL))
) STRICT;
CREATE INDEX idx_women_service_records_resident_id_deleted_at ON women_service_records(resident_id, deleted_at);
CREATE INDEX idx_women_service_records_household_id_deleted_at ON women_service_records(household_id, deleted_at);
CREATE INDEX idx_women_service_records_service_type_service_date ON women_service_records(service_type, service_date);
CREATE INDEX idx_women_service_records_status_service_date ON women_service_records(status, service_date);
CREATE INDEX idx_women_service_records_service_date ON women_service_records(service_date);
CREATE INDEX idx_women_service_records_mediation_case_id ON women_service_records(mediation_case_id);
CREATE INDEX idx_women_service_records_source_import_batch_id ON women_service_records(source_import_batch_id);

-- 妇联活动
CREATE TABLE women_activities (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 活动名称
    activity_type TEXT NOT NULL CHECK (length(trim(activity_type)) > 0), -- 活动类别代码
    activity_date TEXT NOT NULL CHECK (date(activity_date,'+0 days') IS activity_date), -- 活动日期
    location TEXT, -- 活动地点
    content TEXT, -- 活动内容
    summary TEXT, -- 活动总结
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_women_activities_activity_type_activity_date ON women_activities(activity_type, activity_date);
CREATE INDEX idx_women_activities_activity_date ON women_activities(activity_date);
CREATE INDEX idx_women_activities_source_import_batch_id ON women_activities(source_import_batch_id);

-- 妇联活动参与
CREATE TABLE women_activity_members (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    activity_id TEXT NOT NULL REFERENCES women_activities(id) ON DELETE RESTRICT, -- 所属活动
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 参加人员
    participation_status TEXT NOT NULL CHECK (length(trim(participation_status)) > 0), -- 参与状态代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (activity_id, resident_id)
) STRICT;
CREATE INDEX idx_women_activity_members_resident_id ON women_activity_members(resident_id);
CREATE INDEX idx_women_activity_members_source_import_batch_id ON women_activity_members(source_import_batch_id);

-- 选举届次或批次
CREATE TABLE election_batches (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    batch_no TEXT NOT NULL UNIQUE CHECK (length(trim(batch_no)) > 0), -- 届次编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 届次名称
    election_type TEXT NOT NULL CHECK (length(trim(election_type)) > 0), -- 选举类型代码
    start_date TEXT CHECK (date(start_date,'+0 days') IS start_date), -- 开始日期
    end_date TEXT CHECK (date(end_date,'+0 days') IS end_date), -- 结束日期
    election_date TEXT CHECK (date(election_date,'+0 days') IS election_date), -- 选举日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
) STRICT;
CREATE INDEX idx_election_batches_status_start_date ON election_batches(status, start_date);
CREATE INDEX idx_election_batches_election_type_election_date ON election_batches(election_type, election_date);
CREATE INDEX idx_election_batches_source_import_batch_id ON election_batches(source_import_batch_id);

-- 选民资格及登记
CREATE TABLE voter_registrations (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    batch_id TEXT NOT NULL REFERENCES election_batches(id) ON DELETE RESTRICT, -- 选举届次
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 选民个人
    qualification_status TEXT NOT NULL CHECK (length(trim(qualification_status)) > 0), -- 资格核实状态代码
    registration_status TEXT NOT NULL CHECK (length(trim(registration_status)) > 0), -- 登记状态代码
    registration_date TEXT CHECK (date(registration_date,'+0 days') IS registration_date), -- 登记日期
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (batch_id, resident_id)
) STRICT;
CREATE INDEX idx_voter_registrations_batch_id_qualification_status ON voter_registrations(batch_id, qualification_status);
CREATE INDEX idx_voter_registrations_batch_id_registration_status ON voter_registrations(batch_id, registration_status);
CREATE INDEX idx_voter_registrations_registration_date ON voter_registrations(registration_date);
CREATE INDEX idx_voter_registrations_resident_id ON voter_registrations(resident_id);
CREATE INDEX idx_voter_registrations_source_import_batch_id ON voter_registrations(source_import_batch_id);

-- 选民异议与核实记录
CREATE TABLE voter_review_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    registration_id TEXT NOT NULL REFERENCES voter_registrations(id) ON DELETE RESTRICT, -- 被核实登记
    review_type TEXT NOT NULL CHECK (length(trim(review_type)) > 0), -- 异议或核实代码
    review_date TEXT NOT NULL CHECK (date(review_date,'+0 days') IS review_date), -- 办理日期
    description TEXT NOT NULL CHECK (length(trim(description)) > 0), -- 异议或核实说明
    result TEXT, -- 核实结论
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_voter_review_records_registration_id_review_date ON voter_review_records(registration_id, review_date);
CREATE INDEX idx_voter_review_records_review_type_review_date ON voter_review_records(review_type, review_date);
CREATE INDEX idx_voter_review_records_source_import_batch_id ON voter_review_records(source_import_batch_id);

-- 土地地块档案
CREATE TABLE land_parcels (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    parcel_no TEXT NOT NULL UNIQUE CHECK (length(trim(parcel_no)) > 0), -- 地块编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 地块名称
    location TEXT NOT NULL CHECK (length(trim(location)) > 0), -- 位置
    land_type TEXT NOT NULL CHECK (length(trim(land_type)) > 0), -- 土地类别代码
    area_milli_m2 INTEGER NOT NULL CHECK (area_milli_m2 >= 0), -- 面积，千分之一平方米
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_land_parcels_land_type_status ON land_parcels(land_type, status);
CREATE INDEX idx_land_parcels_location ON land_parcels(location);
CREATE INDEX idx_land_parcels_source_import_batch_id ON land_parcels(source_import_batch_id);

-- 承包、流转与租赁合同
CREATE TABLE land_contracts (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    parcel_id TEXT NOT NULL REFERENCES land_parcels(id) ON DELETE RESTRICT, -- 关联地块
    contract_no TEXT NOT NULL UNIQUE CHECK (length(trim(contract_no)) > 0), -- 合同编号，归档后保留
    contract_type TEXT NOT NULL CHECK (length(trim(contract_type)) > 0), -- 合同类型代码
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    counterparty TEXT, -- 合同相对方名称
    start_date TEXT NOT NULL CHECK (date(start_date,'+0 days') IS start_date), -- 合同开始日期
    end_date TEXT CHECK (date(end_date,'+0 days') IS end_date), -- 到期日期
    amount_cents INTEGER CHECK (amount_cents >= 0), -- 合同金额，分
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL)),
    CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
) STRICT;
CREATE INDEX idx_land_contracts_resident_id_deleted_at ON land_contracts(resident_id, deleted_at);
CREATE INDEX idx_land_contracts_household_id_deleted_at ON land_contracts(household_id, deleted_at);
CREATE INDEX idx_land_contracts_parcel_id_start_date ON land_contracts(parcel_id, start_date);
CREATE INDEX idx_land_contracts_contract_type_status ON land_contracts(contract_type, status);
CREATE INDEX idx_land_contracts_status_end_date ON land_contracts(status, end_date);
CREATE INDEX idx_land_contracts_start_date ON land_contracts(start_date);
CREATE INDEX idx_land_contracts_source_import_batch_id ON land_contracts(source_import_batch_id);

-- 宅基地及审批记录
CREATE TABLE homestead_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    homestead_no TEXT NOT NULL UNIQUE CHECK (length(trim(homestead_no)) > 0), -- 宅基地编号，归档后保留
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    location TEXT NOT NULL CHECK (length(trim(location)) > 0), -- 宅基地位置
    area_milli_m2 INTEGER NOT NULL CHECK (area_milli_m2 >= 0), -- 面积，千分之一平方米
    approval_date TEXT CHECK (date(approval_date,'+0 days') IS approval_date), -- 审批日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL))
) STRICT;
CREATE INDEX idx_homestead_records_resident_id_deleted_at ON homestead_records(resident_id, deleted_at);
CREATE INDEX idx_homestead_records_household_id_deleted_at ON homestead_records(household_id, deleted_at);
CREATE INDEX idx_homestead_records_status_approval_date ON homestead_records(status, approval_date);
CREATE INDEX idx_homestead_records_approval_date ON homestead_records(approval_date);
CREATE INDEX idx_homestead_records_source_import_batch_id ON homestead_records(source_import_batch_id);

-- 集体资金收入与支出
CREATE TABLE collective_fund_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    record_date TEXT NOT NULL CHECK (date(record_date,'+0 days') IS record_date), -- 业务发生日期
    direction TEXT NOT NULL CHECK (direction IN ('income', 'expense')), -- 收支方向
    category TEXT NOT NULL CHECK (length(trim(category)) > 0), -- 收支类别代码
    amount_cents INTEGER NOT NULL CHECK (amount_cents >= 1), -- 正数金额，分
    summary TEXT NOT NULL CHECK (length(trim(summary)) > 0), -- 收支摘要
    voucher_no TEXT, -- 凭证号
    handled_by_resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 档案内经手人
    external_handler TEXT, -- 档案外经手人
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (handled_by_resident_id IS NULL OR external_handler IS NULL)
) STRICT;
CREATE INDEX idx_collective_fund_records_record_date ON collective_fund_records(record_date);
CREATE INDEX idx_collective_fund_records_direction_record_date ON collective_fund_records(direction, record_date);
CREATE INDEX idx_collective_fund_records_category_record_date ON collective_fund_records(category, record_date);
CREATE INDEX idx_collective_fund_records_voucher_no ON collective_fund_records(voucher_no);
CREATE INDEX idx_collective_fund_records_handled_by_resident_id ON collective_fund_records(handled_by_resident_id);
CREATE INDEX idx_collective_fund_records_source_import_batch_id ON collective_fund_records(source_import_batch_id);

-- 集体资产档案
CREATE TABLE collective_assets (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    asset_no TEXT NOT NULL UNIQUE CHECK (length(trim(asset_no)) > 0), -- 资产编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 资产名称
    asset_type TEXT NOT NULL CHECK (length(trim(asset_type)) > 0), -- 资产类别代码
    purchase_date TEXT CHECK (date(purchase_date,'+0 days') IS purchase_date), -- 购置日期
    original_value_cents INTEGER CHECK (original_value_cents >= 0), -- 原值，分
    location TEXT, -- 位置
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_collective_assets_asset_type_status ON collective_assets(asset_type, status);
CREATE INDEX idx_collective_assets_purchase_date ON collective_assets(purchase_date);
CREATE INDEX idx_collective_assets_source_import_batch_id ON collective_assets(source_import_batch_id);

-- 集体资源档案
CREATE TABLE collective_resources (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resource_no TEXT NOT NULL UNIQUE CHECK (length(trim(resource_no)) > 0), -- 资源编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 资源名称
    resource_type TEXT NOT NULL CHECK (length(trim(resource_type)) > 0), -- 资源类别代码
    location TEXT, -- 位置
    area_milli_m2 INTEGER CHECK (area_milli_m2 >= 0), -- 面积，千分之一平方米
    quantity_milli INTEGER CHECK (quantity_milli >= 0), -- 数量×1000，按单位代码解释
    quantity_unit TEXT, -- 数量单位代码
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (area_milli_m2 IS NOT NULL OR quantity_milli IS NOT NULL),
    CHECK ((quantity_milli IS NULL) = (quantity_unit IS NULL))
) STRICT;
CREATE INDEX idx_collective_resources_resource_type_status ON collective_resources(resource_type, status);
CREATE INDEX idx_collective_resources_source_import_batch_id ON collective_resources(source_import_batch_id);

-- 集体三资合同
CREATE TABLE collective_contracts (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    contract_no TEXT NOT NULL UNIQUE CHECK (length(trim(contract_no)) > 0), -- 合同编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 合同名称
    contract_type TEXT NOT NULL CHECK (length(trim(contract_type)) > 0), -- 合同类别代码
    counterparty TEXT NOT NULL CHECK (length(trim(counterparty)) > 0), -- 相对方名称
    amount_cents INTEGER CHECK (amount_cents >= 0), -- 合同金额，分
    start_date TEXT NOT NULL CHECK (date(start_date,'+0 days') IS start_date), -- 合同开始日期
    end_date TEXT CHECK (date(end_date,'+0 days') IS end_date), -- 合同结束日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
) STRICT;
CREATE INDEX idx_collective_contracts_status_end_date ON collective_contracts(status, end_date);
CREATE INDEX idx_collective_contracts_contract_type_start_date ON collective_contracts(contract_type, start_date);
CREATE INDEX idx_collective_contracts_start_date ON collective_contracts(start_date);
CREATE INDEX idx_collective_contracts_source_import_batch_id ON collective_contracts(source_import_batch_id);

-- 三资合同与资产或资源多对多关联
CREATE TABLE collective_contract_links (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    contract_id TEXT NOT NULL REFERENCES collective_contracts(id) ON DELETE RESTRICT, -- 所属合同
    asset_id TEXT REFERENCES collective_assets(id) ON DELETE RESTRICT, -- 关联资产
    resource_id TEXT REFERENCES collective_resources(id) ON DELETE RESTRICT, -- 关联资源
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 关系归档时间 UTC
    CHECK ((asset_id IS NULL) <> (resource_id IS NULL))
) STRICT;
CREATE UNIQUE INDEX idx_collective_contract_links_contract_id_asset_id ON collective_contract_links(contract_id, asset_id) WHERE deleted_at IS NULL AND asset_id IS NOT NULL;
CREATE UNIQUE INDEX idx_collective_contract_links_contract_id_resource_id ON collective_contract_links(contract_id, resource_id) WHERE deleted_at IS NULL AND resource_id IS NOT NULL;
CREATE INDEX idx_collective_contract_links_contract_id ON collective_contract_links(contract_id);
CREATE INDEX idx_collective_contract_links_asset_id ON collective_contract_links(asset_id);
CREATE INDEX idx_collective_contract_links_resource_id ON collective_contract_links(resource_id);

-- 村级计生服务记录
CREATE TABLE family_service_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    service_type TEXT NOT NULL CHECK (length(trim(service_type)) > 0), -- 服务类别代码
    service_date TEXT NOT NULL CHECK (date(service_date,'+0 days') IS service_date), -- 服务日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    description TEXT, -- 必要的服务事项说明
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL))
) STRICT;
CREATE INDEX idx_family_service_records_resident_id_deleted_at ON family_service_records(resident_id, deleted_at);
CREATE INDEX idx_family_service_records_household_id_deleted_at ON family_service_records(household_id, deleted_at);
CREATE INDEX idx_family_service_records_service_type_service_date ON family_service_records(service_type, service_date);
CREATE INDEX idx_family_service_records_status_service_date ON family_service_records(status, service_date);
CREATE INDEX idx_family_service_records_service_date ON family_service_records(service_date);
CREATE INDEX idx_family_service_records_source_import_batch_id ON family_service_records(source_import_batch_id);

-- 村级最小范围卫生服务记录
CREATE TABLE health_service_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 服务对象
    service_type TEXT NOT NULL CHECK (length(trim(service_type)) > 0), -- 服务类别代码
    service_date TEXT NOT NULL CHECK (date(service_date,'+0 days') IS service_date), -- 服务日期
    service_provider TEXT, -- 提供服务的机构
    result TEXT, -- 必要的服务办理结果
    next_visit_date TEXT CHECK (date(next_visit_date,'+0 days') IS next_visit_date), -- 可选下次服务日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_health_service_records_resident_id_service_date ON health_service_records(resident_id, service_date);
CREATE INDEX idx_health_service_records_service_type_service_date ON health_service_records(service_type, service_date);
CREATE INDEX idx_health_service_records_status_next_visit_date ON health_service_records(status, next_visit_date);
CREATE INDEX idx_health_service_records_service_date ON health_service_records(service_date);
CREATE INDEX idx_health_service_records_source_import_batch_id ON health_service_records(source_import_batch_id);

-- 按年度的收缴项目
CREATE TABLE collection_projects (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 项目名称
    year INTEGER NOT NULL CHECK (year >= 1900 AND year <= 9999), -- 收缴年度
    subject_type TEXT NOT NULL CHECK (subject_type IN ('resident', 'household')), -- 允许的主体
    standard_cents INTEGER NOT NULL CHECK (standard_cents >= 0), -- 应缴标准，分
    start_date TEXT CHECK (date(start_date,'+0 days') IS start_date), -- 起缴日期
    end_date TEXT CHECK (date(end_date,'+0 days') IS end_date), -- 截止日期
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date),
    UNIQUE (id, subject_type)
) STRICT;
CREATE INDEX idx_collection_projects_year_status ON collection_projects(year, status);
CREATE INDEX idx_collection_projects_end_date ON collection_projects(end_date);
CREATE UNIQUE INDEX idx_collection_projects_year_name_subject_type ON collection_projects(year, name, subject_type) WHERE deleted_at IS NULL;
CREATE INDEX idx_collection_projects_source_import_batch_id ON collection_projects(source_import_batch_id);

-- 项目主体的应缴和实缴记录
CREATE TABLE collection_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    project_id TEXT NOT NULL, -- 所属年度项目
    subject_type TEXT NOT NULL CHECK (subject_type IN ('resident', 'household')), -- 必须与项目一致的主体类型
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    due_cents INTEGER NOT NULL CHECK (due_cents >= 0), -- 应缴，分
    paid_cents INTEGER NOT NULL DEFAULT 0 CHECK (paid_cents >= 0), -- 实缴，分
    payment_date TEXT CHECK (date(payment_date,'+0 days') IS payment_date), -- 缴费日期
    receipt_no TEXT, -- 收据号
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    FOREIGN KEY (project_id, subject_type) REFERENCES collection_projects(id, subject_type) ON DELETE RESTRICT,
    CHECK ((resident_id IS NULL) <> (household_id IS NULL)),
    CHECK ((subject_type = 'resident') = (resident_id IS NOT NULL)),
    CHECK ((paid_cents = 0) OR payment_date IS NOT NULL)
) STRICT;
CREATE INDEX idx_collection_records_resident_id_deleted_at ON collection_records(resident_id, deleted_at);
CREATE INDEX idx_collection_records_household_id_deleted_at ON collection_records(household_id, deleted_at);
CREATE INDEX idx_collection_records_project_id_subject_type ON collection_records(project_id, subject_type);
CREATE INDEX idx_collection_records_payment_date ON collection_records(payment_date);
CREATE INDEX idx_collection_records_receipt_no ON collection_records(receipt_no);
CREATE UNIQUE INDEX idx_collection_records_project_id_resident_id ON collection_records(project_id, resident_id) WHERE deleted_at IS NULL AND resident_id IS NOT NULL;
CREATE UNIQUE INDEX idx_collection_records_project_id_household_id ON collection_records(project_id, household_id) WHERE deleted_at IS NULL AND household_id IS NOT NULL;
CREATE INDEX idx_collection_records_source_import_batch_id ON collection_records(source_import_batch_id);

-- 村务走访记录
CREATE TABLE visit_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    visit_date TEXT NOT NULL CHECK (date(visit_date,'+0 days') IS visit_date), -- 走访日期
    visitor_resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 档案内走访人
    external_visitor TEXT, -- 档案外走访人姓名
    content TEXT NOT NULL CHECK (length(trim(content)) > 0), -- 走访内容
    result TEXT, -- 走访结果
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((resident_id IS NULL) <> (household_id IS NULL)),
    CHECK ((visitor_resident_id IS NULL) <> (external_visitor IS NULL))
) STRICT;
CREATE INDEX idx_visit_records_resident_id_deleted_at ON visit_records(resident_id, deleted_at);
CREATE INDEX idx_visit_records_household_id_deleted_at ON visit_records(household_id, deleted_at);
CREATE INDEX idx_visit_records_visit_date ON visit_records(visit_date);
CREATE INDEX idx_visit_records_visitor_resident_id ON visit_records(visitor_resident_id);
CREATE INDEX idx_visit_records_source_import_batch_id ON visit_records(source_import_batch_id);

-- 村级工程项目档案
CREATE TABLE engineering_projects (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    project_no TEXT NOT NULL UNIQUE CHECK (length(trim(project_no)) > 0), -- 项目编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 项目名称
    location TEXT NOT NULL CHECK (length(trim(location)) > 0), -- 项目地点
    construction_content TEXT NOT NULL CHECK (length(trim(construction_content)) > 0), -- 建设内容
    budget_cents INTEGER CHECK (budget_cents >= 0), -- 预算，分
    contractor TEXT, -- 施工单位
    planned_start TEXT CHECK (date(planned_start,'+0 days') IS planned_start), -- 计划开工日
    planned_end TEXT CHECK (date(planned_end,'+0 days') IS planned_end), -- 计划完工日
    actual_start TEXT CHECK (date(actual_start,'+0 days') IS actual_start), -- 实际开工日
    actual_end TEXT CHECK (date(actual_end,'+0 days') IS actual_end), -- 实际完工日
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (planned_start IS NULL OR planned_end IS NULL OR planned_end >= planned_start),
    CHECK (actual_start IS NULL OR actual_end IS NULL OR actual_end >= actual_start)
) STRICT;
CREATE INDEX idx_engineering_projects_status_planned_end ON engineering_projects(status, planned_end);
CREATE INDEX idx_engineering_projects_actual_end ON engineering_projects(actual_end);
CREATE INDEX idx_engineering_projects_name ON engineering_projects(name);
CREATE INDEX idx_engineering_projects_source_import_batch_id ON engineering_projects(source_import_batch_id);

-- 村务会议及议题归档
CREATE TABLE meeting_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    meeting_no TEXT NOT NULL UNIQUE CHECK (length(trim(meeting_no)) > 0), -- 会议编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 会议名称
    meeting_type TEXT NOT NULL CHECK (length(trim(meeting_type)) > 0), -- 会议类型代码
    meeting_date TEXT NOT NULL CHECK (date(meeting_date,'+0 days') IS meeting_date), -- 会议日期
    location TEXT, -- 地点
    attendee_notes TEXT, -- 参会概况及必要的档案外说明
    agenda TEXT NOT NULL CHECK (length(trim(agenda)) > 0), -- 会议议题
    content TEXT, -- 会议内容
    conclusion TEXT, -- 会议结论
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_meeting_records_meeting_date ON meeting_records(meeting_date);
CREATE INDEX idx_meeting_records_meeting_type_meeting_date ON meeting_records(meeting_type, meeting_date);
CREATE INDEX idx_meeting_records_status_meeting_date ON meeting_records(status, meeting_date);
CREATE INDEX idx_meeting_records_source_import_batch_id ON meeting_records(source_import_batch_id);

-- 会议档案内参会人员
CREATE TABLE meeting_participants (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    meeting_id TEXT NOT NULL REFERENCES meeting_records(id) ON DELETE RESTRICT, -- 所属会议
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 参会人员档案
    role_code TEXT, -- 参会角色代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (meeting_id, resident_id)
) STRICT;
CREATE INDEX idx_meeting_participants_resident_id ON meeting_participants(resident_id);
CREATE INDEX idx_meeting_participants_source_import_batch_id ON meeting_participants(source_import_batch_id);

-- 村务公开条目
CREATE TABLE public_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    public_no TEXT NOT NULL UNIQUE CHECK (length(trim(public_no)) > 0), -- 公开编号，归档后保留
    title TEXT NOT NULL CHECK (length(trim(title)) > 0), -- 公开标题
    category TEXT NOT NULL CHECK (length(trim(category)) > 0), -- 公开类别代码
    meeting_id TEXT REFERENCES meeting_records(id) ON DELETE RESTRICT, -- 来源会议，可空
    public_date TEXT CHECK (date(public_date,'+0 days') IS public_date), -- 公开日期，草稿可空
    content TEXT NOT NULL CHECK (length(trim(content)) > 0), -- 公开内容
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 业务状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_public_records_category_public_date ON public_records(category, public_date);
CREATE INDEX idx_public_records_status_public_date ON public_records(status, public_date);
CREATE INDEX idx_public_records_public_date ON public_records(public_date);
CREATE INDEX idx_public_records_meeting_id ON public_records(meeting_id);
CREATE INDEX idx_public_records_source_import_batch_id ON public_records(source_import_batch_id);

-- 加密附件及业务归属
CREATE TABLE attachments (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    owner_type TEXT, -- 主要归属表，模板、文书和台账值用直接外键时留空
    owner_id TEXT, -- 主要归属记录 UUID
    original_file_name TEXT NOT NULL CHECK (length(trim(original_file_name)) > 0), -- 原文件名，仅文件基本名
    storage_path TEXT NOT NULL UNIQUE CHECK (storage_path = id || '.vma'), -- 加密存储文件名，相对附件根目录
    mime_type TEXT, -- 内容类型
    byte_size INTEGER NOT NULL CHECK (byte_size >= 0), -- 原件字节数
    encrypted_byte_size INTEGER NOT NULL CHECK (encrypted_byte_size >= 0), -- 密文字节数
    sha256 BLOB NOT NULL CHECK (length(sha256) = 32), -- 原件 SHA-256
    encrypted_sha256 BLOB NOT NULL CHECK (length(encrypted_sha256) = 32), -- 密文 SHA-256
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    CHECK ((owner_type IS NULL) = (owner_id IS NULL)),
    CHECK (instr(original_file_name, '/') = 0 AND instr(original_file_name, char(92)) = 0),
    CHECK (encrypted_byte_size = byte_size + 34)
) STRICT;
CREATE INDEX idx_attachments_owner_type_owner_id_deleted_at ON attachments(owner_type, owner_id, deleted_at);
CREATE INDEX idx_attachments_mime_type_created_at ON attachments(mime_type, created_at);


-- Excel 模块字段映射模板
CREATE TABLE import_field_mappings (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    module TEXT NOT NULL CHECK (length(trim(module)) > 0), -- 目标模块代码
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 映射模板名称
    source_headers_json TEXT NOT NULL CHECK (source_headers_json IS NULL OR CASE WHEN json_valid(source_headers_json) THEN json_type(source_headers_json) = 'array' ELSE 0 END), -- 原工作表表头数组
    mapping_json TEXT NOT NULL CHECK (mapping_json IS NULL OR CASE WHEN json_valid(mapping_json) THEN json_type(mapping_json) = 'object' ELSE 0 END), -- 源列到目标字段及转换规则的映射
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    UNIQUE (module, name)
) STRICT;

-- 导入变更和安全撤销所需快照
CREATE TABLE import_batch_changes (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    batch_id TEXT NOT NULL REFERENCES import_batches(id) ON DELETE RESTRICT, -- 导入批次
    sequence_no INTEGER NOT NULL CHECK (sequence_no >= 1), -- 批次内变更顺序
    target_type TEXT NOT NULL CHECK (length(trim(target_type)) > 0), -- 受控目标业务表代码
    target_id TEXT NOT NULL CHECK (length(target_id) = 36 AND substr(target_id,9,1) = '-' AND substr(target_id,14,1) = '-' AND substr(target_id,19,1) = '-' AND substr(target_id,24,1) = '-' AND length(replace(target_id,'-','')) = 32 AND replace(target_id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 目标 UUID，由批次服务按类型验证
    action TEXT NOT NULL CHECK (action IN ('insert', 'update', 'archive')), -- 变更动作
    before_snapshot_enc BLOB CHECK (length(before_snapshot_enc) >= 28), -- 变更前认证加密快照，插入时空
    after_snapshot_enc BLOB NOT NULL CHECK (length(after_snapshot_enc) >= 28), -- 变更后认证加密快照
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    UNIQUE (batch_id, sequence_no),
    CHECK ((action = 'insert') = (before_snapshot_enc IS NULL))
) STRICT;
CREATE INDEX idx_import_batch_changes_target_type_target_id ON import_batch_changes(target_type, target_id);

-- 证明及文书模板库
CREATE TABLE document_templates (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 模板名称
    category TEXT NOT NULL CHECK (length(trim(category)) > 0), -- 模板类别代码
    template_attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE RESTRICT, -- 加密 DOCX 模板附件
    output_type TEXT NOT NULL DEFAULT 'both' CHECK (output_type IN ('docx', 'pdf', 'both')), -- 默认输出格式
    variables_json TEXT NOT NULL CHECK (variables_json IS NULL OR CASE WHEN json_valid(variables_json) THEN json_type(variables_json) = 'object' ELSE 0 END), -- 受控变量定义和档案取值规则
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 模板状态代码
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1), -- 模板版本号
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    UNIQUE (category, name, revision)
) STRICT;
CREATE INDEX idx_document_templates_category_status ON document_templates(category, status);
CREATE INDEX idx_document_templates_template_attachment_id ON document_templates(template_attachment_id);

-- 已生成文书及个人或家庭来源
CREATE TABLE generated_documents (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    template_id TEXT NOT NULL REFERENCES document_templates(id) ON DELETE RESTRICT, -- 渲染所用模板版本
    document_no TEXT NOT NULL UNIQUE CHECK (length(trim(document_no)) > 0), -- 文书编号，归档后保留
    title TEXT NOT NULL CHECK (length(trim(title)) > 0), -- 文书标题
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    generated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (generated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',generated_at) IS generated_at), -- 文书生成时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    CHECK (resident_id IS NULL OR household_id IS NULL)
) STRICT;
CREATE INDEX idx_generated_documents_generated_at ON generated_documents(generated_at);
CREATE INDEX idx_generated_documents_template_id_generated_at ON generated_documents(template_id, generated_at);
CREATE INDEX idx_generated_documents_resident_id ON generated_documents(resident_id);
CREATE INDEX idx_generated_documents_household_id ON generated_documents(household_id);

-- 同一文书的 Word 和 PDF 输出
CREATE TABLE generated_document_outputs (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    document_id TEXT NOT NULL REFERENCES generated_documents(id) ON DELETE RESTRICT, -- 文书生成记录
    format TEXT NOT NULL CHECK (format IN ('docx', 'pdf')), -- 输出格式
    attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE RESTRICT, -- 加密归档的输出文件
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    UNIQUE (document_id, format),
    UNIQUE (attachment_id)
) STRICT;

-- 自定义台账模板及版本
CREATE TABLE custom_ledger_templates (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    code TEXT NOT NULL CHECK (length(trim(code)) > 0), -- 逻辑模板稳定代码
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1), -- 版本号
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 台账名称
    description TEXT, -- 模板说明
    status TEXT NOT NULL CHECK (length(trim(status)) > 0), -- 模板状态字典代码
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    UNIQUE (code, revision)
) STRICT;
CREATE INDEX idx_custom_ledger_templates_status ON custom_ledger_templates(status);

-- 自定义台账字段定义
CREATE TABLE custom_ledger_fields (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    template_id TEXT NOT NULL REFERENCES custom_ledger_templates(id) ON DELETE RESTRICT, -- 所属模板版本
    field_key TEXT NOT NULL CHECK (length(trim(field_key)) > 0), -- 跨版本稳定的字段键
    label TEXT NOT NULL CHECK (length(trim(label)) > 0), -- 显示字段名
    field_type TEXT NOT NULL CHECK (field_type IN ('text', 'long_text', 'integer', 'decimal', 'money', 'date', 'single', 'multi', 'boolean', 'attachment')), -- 台账基本类型
    is_required INTEGER NOT NULL DEFAULT 0 CHECK (is_required >= 0 AND is_required <= 1), -- 保存记录时是否必填
    sort_order INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0), -- 显示顺序
    options_json TEXT CHECK (options_json IS NULL OR CASE WHEN json_valid(options_json) THEN json_type(options_json) = 'array' ELSE 0 END), -- 单选或多选选项数组
    description TEXT, -- 校验或输入说明
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    UNIQUE (template_id, field_key),
    UNIQUE (id, template_id, field_type),
    CHECK ((field_type IN ('single','multi')) = (options_json IS NOT NULL)),
    CHECK (options_json IS NULL OR json_array_length(options_json) > 0)
) STRICT;
CREATE INDEX idx_custom_ledger_fields_template_id_sort_order ON custom_ledger_fields(template_id, sort_order);

-- 自定义台账记录
CREATE TABLE custom_ledger_records (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    template_id TEXT NOT NULL REFERENCES custom_ledger_templates(id) ON DELETE RESTRICT, -- 填报时绑定的模板版本
    record_no TEXT NOT NULL CHECK (length(trim(record_no)) > 0), -- 模板内的记录编号
    record_date TEXT CHECK (date(record_date,'+0 days') IS record_date), -- 业务记录日期
    resident_id TEXT REFERENCES residents(id) ON DELETE RESTRICT, -- 个人业务主体
    household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 家庭业务主体
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    UNIQUE (template_id, record_no),
    UNIQUE (id, template_id),
    CHECK (resident_id IS NULL OR household_id IS NULL)
) STRICT;
CREATE INDEX idx_custom_ledger_records_template_id_record_date ON custom_ledger_records(template_id, record_date);
CREATE INDEX idx_custom_ledger_records_record_date ON custom_ledger_records(record_date);
CREATE INDEX idx_custom_ledger_records_resident_id ON custom_ledger_records(resident_id);
CREATE INDEX idx_custom_ledger_records_household_id ON custom_ledger_records(household_id);
CREATE INDEX idx_custom_ledger_records_source_import_batch_id ON custom_ledger_records(source_import_batch_id);

-- 按类型存储的自定义台账字段值
CREATE TABLE custom_ledger_values (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    record_id TEXT NOT NULL, -- 所属台账记录
    field_id TEXT NOT NULL, -- 字段定义
    template_id TEXT NOT NULL, -- 受两条组合外键约束的模板版本
    field_type TEXT NOT NULL CHECK (field_type IN ('text', 'long_text', 'integer', 'decimal', 'money', 'date', 'single', 'multi', 'boolean', 'attachment')), -- 受组合外键约束的字段类型
    text_value TEXT, -- 文本、长文本、规范化精确小数字符串或单选代码
    integer_value INTEGER, -- 整数、分或布尔值 0/1
    date_value TEXT CHECK (date(date_value,'+0 days') IS date_value), -- 日期值
    multi_value_json TEXT CHECK (multi_value_json IS NULL OR CASE WHEN json_valid(multi_value_json) THEN json_type(multi_value_json) = 'array' ELSE 0 END), -- 多选代码数组
    attachment_id TEXT REFERENCES attachments(id) ON DELETE RESTRICT, -- 台账值关联的附件
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    FOREIGN KEY (record_id, template_id) REFERENCES custom_ledger_records(id, template_id) ON DELETE RESTRICT,
    FOREIGN KEY (field_id, template_id, field_type) REFERENCES custom_ledger_fields(id, template_id, field_type) ON DELETE RESTRICT,
    UNIQUE (record_id, field_id),
    CHECK ((text_value IS NOT NULL) = (field_type IN ('text','long_text','decimal','single'))),
    CHECK ((integer_value IS NOT NULL) = (field_type IN ('integer','money','boolean'))),
    CHECK ((date_value IS NOT NULL) = (field_type = 'date')),
    CHECK ((multi_value_json IS NOT NULL) = (field_type = 'multi')),
    CHECK ((attachment_id IS NOT NULL) = (field_type = 'attachment')),
    CHECK (field_type <> 'boolean' OR integer_value IN (0,1))
) STRICT;
CREATE INDEX idx_custom_ledger_values_field_id_template_id_field_type ON custom_ledger_values(field_id, template_id, field_type);
CREATE INDEX idx_custom_ledger_values_field_id_date_value ON custom_ledger_values(field_id, date_value);
CREATE INDEX idx_custom_ledger_values_field_id_integer_value ON custom_ledger_values(field_id, integer_value);
CREATE INDEX idx_custom_ledger_values_attachment_id ON custom_ledger_values(attachment_id);

-- 首页待办与本地提醒
CREATE TABLE reminders (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    title TEXT NOT NULL CHECK (length(trim(title)) > 0), -- 待办标题
    description TEXT, -- 提示说明
    due_at TEXT CHECK (due_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',due_at) IS due_at), -- 提醒时间 UTC
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'done', 'dismissed')), -- 处理状态
    target_type TEXT, -- 可选定位的业务模块类型
    target_id TEXT CHECK (target_id IS NULL OR (length(target_id) = 36 AND substr(target_id,9,1) = '-' AND substr(target_id,14,1) = '-' AND substr(target_id,19,1) = '-' AND substr(target_id,24,1) = '-' AND length(replace(target_id,'-','')) = 32 AND replace(target_id,'-','') NOT GLOB '*[^0-9a-f]*')), -- 可选业务目标 UUID
    completed_at TEXT CHECK (completed_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',completed_at) IS completed_at), -- 完成时间 UTC
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    CHECK ((target_type IS NULL) = (target_id IS NULL)),
    CHECK ((status = 'done') = (completed_at IS NOT NULL))
) STRICT;
CREATE INDEX idx_reminders_status_due_at ON reminders(status, due_at);
CREATE INDEX idx_reminders_target_type_target_id ON reminders(target_type, target_id);

-- 最小化操作历史
CREATE TABLE operation_logs (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    operated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (operated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',operated_at) IS operated_at), -- 操作时间 UTC
    module TEXT NOT NULL CHECK (length(trim(module)) > 0), -- 模块代码
    action TEXT NOT NULL CHECK (length(trim(action)) > 0), -- 新增、修改、归档、导入、导出、打印、备份、恢复等动作代码
    outcome TEXT NOT NULL CHECK (outcome IN ('success', 'failure', 'cancelled')), -- 操作结果
    target_type TEXT, -- 目标逻辑类型
    target_id TEXT CHECK (target_id IS NULL OR (length(target_id) = 36 AND substr(target_id,9,1) = '-' AND substr(target_id,14,1) = '-' AND substr(target_id,19,1) = '-' AND substr(target_id,24,1) = '-' AND length(replace(target_id,'-','')) = 32 AND replace(target_id,'-','') NOT GLOB '*[^0-9a-f]*')), -- 目标 UUID，仅供历史定位
    summary_code TEXT, -- 安全摘要或错误代码，禁止个人敏感信息
    import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 相关导入批次
    CHECK (target_id IS NULL OR target_type IS NOT NULL)
) STRICT;
CREATE INDEX idx_operation_logs_operated_at ON operation_logs(operated_at);
CREATE INDEX idx_operation_logs_module_operated_at ON operation_logs(module, operated_at);
CREATE INDEX idx_operation_logs_action_operated_at ON operation_logs(action, operated_at);
CREATE INDEX idx_operation_logs_target_type_target_id ON operation_logs(target_type, target_id);
CREATE INDEX idx_operation_logs_import_batch_id ON operation_logs(import_batch_id);

-- 本地备份及恢复校验历史
CREATE TABLE backup_history (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    file_name TEXT NOT NULL CHECK (length(trim(file_name)) > 0), -- 加密备份文件基本名
    mode TEXT NOT NULL CHECK (mode IN ('manual', 'automatic', 'before_restore')), -- 触发方式
    protection TEXT NOT NULL CHECK (protection IN ('device', 'portable_password')), -- 保护方式
    schema_version INTEGER NOT NULL CHECK (schema_version >= 1), -- 数据库结构版本
    format_version INTEGER NOT NULL CHECK (format_version >= 1), -- 备份包格式版本
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'verified', 'failed', 'removed')), -- 备份结果
    byte_size INTEGER CHECK (byte_size >= 0), -- 备份大小字节数
    sha256 BLOB CHECK (length(sha256) = 32), -- 加密包 SHA-256
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (started_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',started_at) IS started_at), -- 开始时间 UTC
    finished_at TEXT CHECK (finished_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',finished_at) IS finished_at), -- 结束时间 UTC
    verified_at TEXT CHECK (verified_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',verified_at) IS verified_at), -- 最近成功校验时间 UTC
    result_code TEXT, -- 结果码，禁止密钥或路径
    CHECK ((status = 'pending') = (finished_at IS NULL)),
    CHECK ((status NOT IN ('verified','removed')) OR (verified_at IS NOT NULL AND sha256 IS NOT NULL AND byte_size IS NOT NULL)),
    CHECK (finished_at IS NULL OR finished_at >= started_at)
) STRICT;
CREATE INDEX idx_backup_history_status_started_at ON backup_history(status, started_at);
CREATE INDEX idx_backup_history_mode_started_at ON backup_history(mode, started_at);

-- 本地系统及打印配置
CREATE TABLE app_settings (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    key TEXT NOT NULL UNIQUE CHECK (length(trim(key)) > 0), -- 设置代码，如机构信息、打印机和窗口偏好
    value_json TEXT NOT NULL CHECK (json_valid(value_json)), -- 经设置服务校验的 JSON，禁止存放密钥及密码明文
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at) -- 更新时间 UTC
) STRICT;

-- 本地打印中心任务
CREATE TABLE print_jobs (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    source_attachment_id TEXT REFERENCES attachments(id) ON DELETE RESTRICT, -- 关联生成件，可空
    title TEXT NOT NULL CHECK (length(trim(title)) > 0), -- 打印任务名称
    source_type TEXT NOT NULL CHECK (length(trim(source_type)) > 0), -- 文书、名单、台账或报表来源类型
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'submitted', 'failed', 'cancelled')), -- 任务状态
    printer_name TEXT, -- 本地打印机显示名
    paper_code TEXT, -- 纸张规格代码
    copies INTEGER NOT NULL DEFAULT 1 CHECK (copies >= 1), -- 份数
    requested_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (requested_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',requested_at) IS requested_at), -- 发起时间 UTC
    finished_at TEXT CHECK (finished_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',finished_at) IS finished_at), -- 任务完成时间 UTC
    result_code TEXT, -- 系统返回结果码
    CHECK ((status = 'queued') = (finished_at IS NULL))
) STRICT;
CREATE INDEX idx_print_jobs_status_requested_at ON print_jobs(status, requested_at);
CREATE INDEX idx_print_jobs_source_type_requested_at ON print_jobs(source_type, requested_at);
CREATE INDEX idx_print_jobs_source_attachment_id ON print_jobs(source_attachment_id);
-- 收缴状态和欠缴由唯一的应缴、实缴金额推导。
CREATE VIEW collection_balances AS
SELECT id, project_id, subject_type, resident_id, household_id, due_cents, paid_cents,
       max(due_cents - paid_cents, 0) AS unpaid_cents,
       CASE WHEN paid_cents >= due_cents THEN 'paid'
            WHEN paid_cents = 0 THEN 'unpaid' ELSE 'partial' END AS payment_status
FROM collection_records WHERE deleted_at IS NULL;

-- 资料归属触发器在全部业务表建立后安装。
CREATE TRIGGER guard_attachment_owner_insert
BEFORE INSERT ON attachments WHEN NEW.owner_type IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'invalid attachment owner')
    WHERE NOT (CASE NEW.owner_type
        WHEN 'residents' THEN EXISTS (SELECT 1 FROM residents WHERE id = NEW.owner_id)
        WHEN 'households' THEN EXISTS (SELECT 1 FROM households WHERE id = NEW.owner_id)
        WHEN 'resident_events' THEN EXISTS (SELECT 1 FROM resident_events WHERE id = NEW.owner_id)
        WHEN 'household_events' THEN EXISTS (SELECT 1 FROM household_events WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_cases' THEN EXISTS (SELECT 1 FROM civil_affairs_cases WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_reviews' THEN EXISTS (SELECT 1 FROM civil_affairs_reviews WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_support_records' THEN EXISTS (SELECT 1 FROM civil_affairs_support_records WHERE id = NEW.owner_id)
        WHEN 'party_profiles' THEN EXISTS (SELECT 1 FROM party_profiles WHERE id = NEW.owner_id)
        WHEN 'party_activities' THEN EXISTS (SELECT 1 FROM party_activities WHERE id = NEW.owner_id)
        WHEN 'women_service_records' THEN EXISTS (SELECT 1 FROM women_service_records WHERE id = NEW.owner_id)
        WHEN 'women_activities' THEN EXISTS (SELECT 1 FROM women_activities WHERE id = NEW.owner_id)
        WHEN 'voter_review_records' THEN EXISTS (SELECT 1 FROM voter_review_records WHERE id = NEW.owner_id)
        WHEN 'land_parcels' THEN EXISTS (SELECT 1 FROM land_parcels WHERE id = NEW.owner_id)
        WHEN 'land_contracts' THEN EXISTS (SELECT 1 FROM land_contracts WHERE id = NEW.owner_id)
        WHEN 'homestead_records' THEN EXISTS (SELECT 1 FROM homestead_records WHERE id = NEW.owner_id)
        WHEN 'collective_fund_records' THEN EXISTS (SELECT 1 FROM collective_fund_records WHERE id = NEW.owner_id)
        WHEN 'collective_assets' THEN EXISTS (SELECT 1 FROM collective_assets WHERE id = NEW.owner_id)
        WHEN 'collective_resources' THEN EXISTS (SELECT 1 FROM collective_resources WHERE id = NEW.owner_id)
        WHEN 'collective_contracts' THEN EXISTS (SELECT 1 FROM collective_contracts WHERE id = NEW.owner_id)
        WHEN 'family_service_records' THEN EXISTS (SELECT 1 FROM family_service_records WHERE id = NEW.owner_id)
        WHEN 'health_service_records' THEN EXISTS (SELECT 1 FROM health_service_records WHERE id = NEW.owner_id)
        WHEN 'collection_records' THEN EXISTS (SELECT 1 FROM collection_records WHERE id = NEW.owner_id)
        WHEN 'visit_records' THEN EXISTS (SELECT 1 FROM visit_records WHERE id = NEW.owner_id)
        WHEN 'governance_events' THEN EXISTS (SELECT 1 FROM governance_events WHERE id = NEW.owner_id)
        WHEN 'mediation_cases' THEN EXISTS (SELECT 1 FROM mediation_cases WHERE id = NEW.owner_id)
        WHEN 'engineering_projects' THEN EXISTS (SELECT 1 FROM engineering_projects WHERE id = NEW.owner_id)
        WHEN 'meeting_records' THEN EXISTS (SELECT 1 FROM meeting_records WHERE id = NEW.owner_id)
        WHEN 'public_records' THEN EXISTS (SELECT 1 FROM public_records WHERE id = NEW.owner_id)
        WHEN 'custom_ledger_records' THEN EXISTS (SELECT 1 FROM custom_ledger_records WHERE id = NEW.owner_id)
        ELSE 0 END);
END;
CREATE TRIGGER guard_attachment_owner_update
BEFORE UPDATE OF owner_type, owner_id ON attachments WHEN NEW.owner_type IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'invalid attachment owner')
    WHERE NOT (CASE NEW.owner_type
        WHEN 'residents' THEN EXISTS (SELECT 1 FROM residents WHERE id = NEW.owner_id)
        WHEN 'households' THEN EXISTS (SELECT 1 FROM households WHERE id = NEW.owner_id)
        WHEN 'resident_events' THEN EXISTS (SELECT 1 FROM resident_events WHERE id = NEW.owner_id)
        WHEN 'household_events' THEN EXISTS (SELECT 1 FROM household_events WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_cases' THEN EXISTS (SELECT 1 FROM civil_affairs_cases WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_reviews' THEN EXISTS (SELECT 1 FROM civil_affairs_reviews WHERE id = NEW.owner_id)
        WHEN 'civil_affairs_support_records' THEN EXISTS (SELECT 1 FROM civil_affairs_support_records WHERE id = NEW.owner_id)
        WHEN 'party_profiles' THEN EXISTS (SELECT 1 FROM party_profiles WHERE id = NEW.owner_id)
        WHEN 'party_activities' THEN EXISTS (SELECT 1 FROM party_activities WHERE id = NEW.owner_id)
        WHEN 'women_service_records' THEN EXISTS (SELECT 1 FROM women_service_records WHERE id = NEW.owner_id)
        WHEN 'women_activities' THEN EXISTS (SELECT 1 FROM women_activities WHERE id = NEW.owner_id)
        WHEN 'voter_review_records' THEN EXISTS (SELECT 1 FROM voter_review_records WHERE id = NEW.owner_id)
        WHEN 'land_parcels' THEN EXISTS (SELECT 1 FROM land_parcels WHERE id = NEW.owner_id)
        WHEN 'land_contracts' THEN EXISTS (SELECT 1 FROM land_contracts WHERE id = NEW.owner_id)
        WHEN 'homestead_records' THEN EXISTS (SELECT 1 FROM homestead_records WHERE id = NEW.owner_id)
        WHEN 'collective_fund_records' THEN EXISTS (SELECT 1 FROM collective_fund_records WHERE id = NEW.owner_id)
        WHEN 'collective_assets' THEN EXISTS (SELECT 1 FROM collective_assets WHERE id = NEW.owner_id)
        WHEN 'collective_resources' THEN EXISTS (SELECT 1 FROM collective_resources WHERE id = NEW.owner_id)
        WHEN 'collective_contracts' THEN EXISTS (SELECT 1 FROM collective_contracts WHERE id = NEW.owner_id)
        WHEN 'family_service_records' THEN EXISTS (SELECT 1 FROM family_service_records WHERE id = NEW.owner_id)
        WHEN 'health_service_records' THEN EXISTS (SELECT 1 FROM health_service_records WHERE id = NEW.owner_id)
        WHEN 'collection_records' THEN EXISTS (SELECT 1 FROM collection_records WHERE id = NEW.owner_id)
        WHEN 'visit_records' THEN EXISTS (SELECT 1 FROM visit_records WHERE id = NEW.owner_id)
        WHEN 'governance_events' THEN EXISTS (SELECT 1 FROM governance_events WHERE id = NEW.owner_id)
        WHEN 'mediation_cases' THEN EXISTS (SELECT 1 FROM mediation_cases WHERE id = NEW.owner_id)
        WHEN 'engineering_projects' THEN EXISTS (SELECT 1 FROM engineering_projects WHERE id = NEW.owner_id)
        WHEN 'meeting_records' THEN EXISTS (SELECT 1 FROM meeting_records WHERE id = NEW.owner_id)
        WHEN 'public_records' THEN EXISTS (SELECT 1 FROM public_records WHERE id = NEW.owner_id)
        WHEN 'custom_ledger_records' THEN EXISTS (SELECT 1 FROM custom_ledger_records WHERE id = NEW.owner_id)
        ELSE 0 END);
END;
CREATE TRIGGER restrict_attachment_owner_residents
BEFORE DELETE ON residents
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'residents' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_households
BEFORE DELETE ON households
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'households' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_resident_events
BEFORE DELETE ON resident_events
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'resident_events' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_household_events
BEFORE DELETE ON household_events
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'household_events' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_civil_affairs_cases
BEFORE DELETE ON civil_affairs_cases
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'civil_affairs_cases' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_civil_affairs_reviews
BEFORE DELETE ON civil_affairs_reviews
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'civil_affairs_reviews' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_civil_affairs_support_records
BEFORE DELETE ON civil_affairs_support_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'civil_affairs_support_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_party_profiles
BEFORE DELETE ON party_profiles
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'party_profiles' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_party_activities
BEFORE DELETE ON party_activities
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'party_activities' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_women_service_records
BEFORE DELETE ON women_service_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'women_service_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_women_activities
BEFORE DELETE ON women_activities
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'women_activities' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_voter_review_records
BEFORE DELETE ON voter_review_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'voter_review_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_land_parcels
BEFORE DELETE ON land_parcels
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'land_parcels' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_land_contracts
BEFORE DELETE ON land_contracts
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'land_contracts' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_homestead_records
BEFORE DELETE ON homestead_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'homestead_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_collective_fund_records
BEFORE DELETE ON collective_fund_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'collective_fund_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_collective_assets
BEFORE DELETE ON collective_assets
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'collective_assets' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_collective_resources
BEFORE DELETE ON collective_resources
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'collective_resources' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_collective_contracts
BEFORE DELETE ON collective_contracts
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'collective_contracts' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_family_service_records
BEFORE DELETE ON family_service_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'family_service_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_health_service_records
BEFORE DELETE ON health_service_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'health_service_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_collection_records
BEFORE DELETE ON collection_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'collection_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_visit_records
BEFORE DELETE ON visit_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'visit_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_governance_events
BEFORE DELETE ON governance_events
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'governance_events' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_mediation_cases
BEFORE DELETE ON mediation_cases
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'mediation_cases' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_engineering_projects
BEFORE DELETE ON engineering_projects
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'engineering_projects' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_meeting_records
BEFORE DELETE ON meeting_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'meeting_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_public_records
BEFORE DELETE ON public_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'public_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
CREATE TRIGGER restrict_attachment_owner_custom_ledger_records
BEFORE DELETE ON custom_ledger_records
WHEN EXISTS (SELECT 1 FROM attachments WHERE owner_type = 'custom_ledger_records' AND owner_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'record owns an attachment');
END;
