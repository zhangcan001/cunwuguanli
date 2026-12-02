-- Excel / CSV 导入批次
CREATE TABLE import_batches (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    file_name TEXT NOT NULL CHECK (length(trim(file_name)) > 0), -- 来源文件基本名，去掉绝对路径
    module TEXT NOT NULL CHECK (length(trim(module)) > 0), -- 目标模块代码
    worksheet TEXT, -- 工作表名称，CSV 可空
    source_sha256 TEXT NOT NULL CHECK (length(source_sha256) = 64 AND source_sha256 NOT GLOB '*[^0-9a-f]*'), -- 来源文件 SHA-256
    status TEXT NOT NULL DEFAULT 'preview' CHECK (status IN ('preview', 'committed', 'failed', 'reverted')), -- 批次状态
    total_rows INTEGER NOT NULL DEFAULT 0 CHECK (total_rows >= 0), -- 源数据总行数
    inserted_rows INTEGER NOT NULL DEFAULT 0 CHECK (inserted_rows >= 0), -- 新增行数
    updated_rows INTEGER NOT NULL DEFAULT 0 CHECK (updated_rows >= 0), -- 更新行数
    invalid_rows INTEGER NOT NULL DEFAULT 0 CHECK (invalid_rows >= 0), -- 异常行数
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (started_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',started_at) IS started_at), -- 开始时间 UTC
    finished_at TEXT CHECK (finished_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',finished_at) IS finished_at), -- 结束时间 UTC
    reverted_at TEXT CHECK (reverted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',reverted_at) IS reverted_at), -- 撤销时间 UTC
    CHECK (inserted_rows + updated_rows + invalid_rows <= total_rows),
    CHECK (finished_at IS NULL OR finished_at >= started_at),
    CHECK (reverted_at IS NULL OR (finished_at IS NOT NULL AND reverted_at >= finished_at)),
    CHECK ((status = 'preview') = (finished_at IS NULL)),
    CHECK ((status = 'reverted') = (reverted_at IS NOT NULL))
) STRICT;
CREATE INDEX idx_import_batches_module_started_at ON import_batches(module, started_at);
CREATE INDEX idx_import_batches_status ON import_batches(status);

-- 可维护业务字典分类
CREATE TABLE dict_categories (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    code TEXT NOT NULL UNIQUE CHECK (length(trim(code)) > 0), -- 字典命名空间，稳定代码
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 显示名称
    description TEXT, -- 使用范围
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at) -- 归档时间 UTC
) STRICT;

-- 可维护字典项
CREATE TABLE dict_items (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    category_id TEXT NOT NULL REFERENCES dict_categories(id) ON DELETE RESTRICT, -- 所属字典分类
    code TEXT NOT NULL CHECK (length(trim(code)) > 0), -- 本分类内的稳定业务代码
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 显示值
    sort_order INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0), -- 显示顺序
    is_enabled INTEGER NOT NULL DEFAULT 1 CHECK (is_enabled >= 0 AND is_enabled <= 1), -- 是否允许新增使用
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    UNIQUE (category_id, code)
) STRICT;
CREATE INDEX idx_dict_items_category_id_is_enabled_sort_order ON dict_items(category_id, is_enabled, sort_order);

-- 村民个人档案
CREATE TABLE residents (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    archive_no TEXT NOT NULL UNIQUE CHECK (length(trim(archive_no)) > 0), -- 个人档案编号，归档后保留
    name TEXT NOT NULL CHECK (length(trim(name)) > 0), -- 姓名，允许重名
    gender TEXT NOT NULL DEFAULT 'unknown' CHECK (length(trim(gender)) > 0), -- 性别字典代码
    birth_date TEXT CHECK (date(birth_date,'+0 days') IS birth_date), -- 出生日期，年龄按此动态计算
    id_number_enc BLOB CHECK (length(id_number_enc) >= 28), -- 身份证字段级 AES-256-GCM 信封
    id_number_hmac TEXT UNIQUE CHECK (length(id_number_hmac) = 64 AND id_number_hmac NOT GLOB '*[^0-9a-f]*'), -- 标准化身份证 HMAC-SHA-256 十六进制指纹
    phone_enc BLOB CHECK (length(phone_enc) >= 28), -- 电话字段级 AES-256-GCM 信封
    phone_hmac TEXT CHECK (length(phone_hmac) = 64 AND phone_hmac NOT GLOB '*[^0-9a-f]*'), -- 标准化电话 HMAC-SHA-256 十六进制指纹，允许共享
    hukou_type TEXT, -- 户籍性质字典代码
    hukou_status TEXT, -- 户籍状态字典代码
    registered_address TEXT, -- 户籍地址
    current_address TEXT, -- 现住址
    residence_status TEXT, -- 居住状态字典代码
    education_level TEXT, -- 文化程度字典代码
    occupation TEXT, -- 职业
    resident_status TEXT NOT NULL DEFAULT 'active' CHECK (length(trim(resident_status)) > 0), -- 人口状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK ((id_number_enc IS NULL) = (id_number_hmac IS NULL)),
    CHECK (phone_hmac IS NULL OR phone_enc IS NOT NULL)
) STRICT;
CREATE INDEX idx_residents_name ON residents(name COLLATE NOCASE);
CREATE INDEX idx_residents_birth_date ON residents(birth_date);
CREATE INDEX idx_residents_resident_status_deleted_at ON residents(resident_status, deleted_at);
CREATE INDEX idx_residents_phone_hmac ON residents(phone_hmac);
CREATE INDEX idx_residents_source_import_batch_id ON residents(source_import_batch_id);

-- 家庭独立档案
CREATE TABLE households (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    household_no TEXT NOT NULL UNIQUE CHECK (length(trim(household_no)) > 0), -- 家庭档案编号，归档后保留
    household_name TEXT NOT NULL CHECK (length(trim(household_name)) > 0), -- 家庭名称
    address TEXT, -- 家庭住址
    household_status TEXT NOT NULL DEFAULT 'active' CHECK (length(trim(household_status)) > 0), -- 家庭状态字典代码
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 归档时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_households_household_name ON households(household_name COLLATE NOCASE);
CREATE INDEX idx_households_household_status_deleted_at ON households(household_status, deleted_at);
CREATE INDEX idx_households_source_import_batch_id ON households(source_import_batch_id);

-- 个人与家庭的历史成员关系
CREATE TABLE household_members (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    household_id TEXT NOT NULL REFERENCES households(id) ON DELETE RESTRICT, -- 所属家庭
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 成员个人档案
    relationship TEXT NOT NULL CHECK (length(trim(relationship)) > 0), -- 与户主的关系代码
    is_head INTEGER NOT NULL DEFAULT 0 CHECK (is_head >= 0 AND is_head <= 1), -- 此段关系是否为户主
    is_current INTEGER NOT NULL DEFAULT 1 CHECK (is_current >= 0 AND is_current <= 1), -- 此段关系是否当前有效
    start_date TEXT NOT NULL CHECK (date(start_date,'+0 days') IS start_date), -- 有效起日，含当日
    end_date TEXT CHECK (date(end_date,'+0 days') IS end_date), -- 有效止日，不含当日
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at), -- 作废时间 UTC，仅用于纠错
    CHECK ((is_current = 1) = (end_date IS NULL)),
    CHECK (end_date IS NULL OR end_date >= start_date),
    CHECK (deleted_at IS NULL OR is_current = 0),
    UNIQUE (id, resident_id)
) STRICT;
CREATE UNIQUE INDEX uq_resident_current_household ON household_members(resident_id) WHERE is_current = 1 AND deleted_at IS NULL;
CREATE UNIQUE INDEX uq_household_current_head ON household_members(household_id) WHERE is_current = 1 AND is_head = 1 AND deleted_at IS NULL;
CREATE INDEX idx_household_members_household_id_start_date ON household_members(household_id, start_date);
CREATE INDEX idx_household_members_resident_id_start_date ON household_members(resident_id, start_date);
CREATE TRIGGER guard_household_members_insert
BEFORE INSERT ON household_members
WHEN NEW.deleted_at IS NULL AND (NEW.end_date IS NULL OR NEW.end_date > NEW.start_date)
BEGIN
    SELECT RAISE(ABORT, 'overlapping household membership')
    WHERE EXISTS (
        SELECT 1 FROM household_members AS old
        WHERE old.id <> NEW.id AND old.resident_id = NEW.resident_id AND old.deleted_at IS NULL
          AND (old.end_date IS NULL OR old.end_date > old.start_date)
          AND (old.end_date IS NULL OR NEW.start_date < old.end_date)
          AND (NEW.end_date IS NULL OR old.start_date < NEW.end_date)
    );
    SELECT RAISE(ABORT, 'overlapping household head terms')
    WHERE NEW.is_head = 1 AND EXISTS (
        SELECT 1 FROM household_members AS old
        WHERE old.id <> NEW.id AND old.household_id = NEW.household_id AND old.is_head = 1 AND old.deleted_at IS NULL
          AND (old.end_date IS NULL OR old.end_date > old.start_date)
          AND (old.end_date IS NULL OR NEW.start_date < old.end_date)
          AND (NEW.end_date IS NULL OR old.start_date < NEW.end_date)
    );
END;
CREATE TRIGGER guard_household_members_update
BEFORE UPDATE OF household_id, resident_id, is_head, start_date, end_date, deleted_at ON household_members
WHEN NEW.deleted_at IS NULL AND (NEW.end_date IS NULL OR NEW.end_date > NEW.start_date)
BEGIN
    SELECT RAISE(ABORT, 'overlapping household membership')
    WHERE EXISTS (
        SELECT 1 FROM household_members AS old
        WHERE old.id <> NEW.id AND old.resident_id = NEW.resident_id AND old.deleted_at IS NULL
          AND (old.end_date IS NULL OR old.end_date > old.start_date)
          AND (old.end_date IS NULL OR NEW.start_date < old.end_date)
          AND (NEW.end_date IS NULL OR old.start_date < NEW.end_date)
    );
    SELECT RAISE(ABORT, 'overlapping household head terms')
    WHERE NEW.is_head = 1 AND EXISTS (
        SELECT 1 FROM household_members AS old
        WHERE old.id <> NEW.id AND old.household_id = NEW.household_id AND old.is_head = 1 AND old.deleted_at IS NULL
          AND (old.end_date IS NULL OR old.end_date > old.start_date)
          AND (old.end_date IS NULL OR NEW.start_date < old.end_date)
          AND (NEW.end_date IS NULL OR old.start_date < NEW.end_date)
    );
END;

-- 人口变动历史
CREATE TABLE resident_events (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 发生变动的人员
    event_type TEXT NOT NULL CHECK (length(trim(event_type)) > 0), -- 出生、迁移、死亡、更正等事件代码
    event_date TEXT NOT NULL CHECK (date(event_date,'+0 days') IS event_date), -- 变动生效日期
    old_status TEXT, -- 原人口状态代码
    new_status TEXT, -- 新人口状态代码
    old_address TEXT, -- 原地址
    new_address TEXT, -- 新地址
    source TEXT, -- 变动来源说明
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT -- 来源导入批次
) STRICT;
CREATE INDEX idx_resident_events_resident_id_event_date ON resident_events(resident_id, event_date);
CREATE INDEX idx_resident_events_event_type_event_date ON resident_events(event_type, event_date);
CREATE INDEX idx_resident_events_source_import_batch_id ON resident_events(source_import_batch_id);

-- 家庭变动历史
CREATE TABLE household_events (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    event_type TEXT NOT NULL CHECK (length(trim(event_type)) > 0), -- 分户、并户、户主变更等事件代码
    old_household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 旧家庭
    new_household_id TEXT REFERENCES households(id) ON DELETE RESTRICT, -- 新家庭，户主变更可与旧家庭相同
    event_date TEXT NOT NULL CHECK (date(event_date,'+0 days') IS event_date), -- 事件生效日期
    description TEXT, -- 变动说明
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    source_import_batch_id TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 来源导入批次
    CHECK (old_household_id IS NOT NULL OR new_household_id IS NOT NULL)
) STRICT;
CREATE INDEX idx_household_events_event_date ON household_events(event_date);
CREATE INDEX idx_household_events_old_household_id ON household_events(old_household_id);
CREATE INDEX idx_household_events_new_household_id ON household_events(new_household_id);
CREATE INDEX idx_household_events_source_import_batch_id ON household_events(source_import_batch_id);

-- 家庭事件涉及的个人与前后关系
CREATE TABLE household_event_members (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    event_id TEXT NOT NULL REFERENCES household_events(id) ON DELETE RESTRICT, -- 家庭变动事件
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE RESTRICT, -- 受影响成员
    old_membership_id TEXT, -- 旧成员关系
    new_membership_id TEXT, -- 新成员关系
    UNIQUE (event_id, resident_id),
    CHECK (old_membership_id IS NOT NULL OR new_membership_id IS NOT NULL),
    CHECK (old_membership_id IS NULL OR new_membership_id IS NULL OR old_membership_id <> new_membership_id),
    FOREIGN KEY (old_membership_id, resident_id) REFERENCES household_members(id, resident_id) ON DELETE RESTRICT,
    FOREIGN KEY (new_membership_id, resident_id) REFERENCES household_members(id, resident_id) ON DELETE RESTRICT
) STRICT;
CREATE INDEX idx_household_event_members_old_membership_id_resident_id ON household_event_members(old_membership_id, resident_id);
CREATE INDEX idx_household_event_members_new_membership_id_resident_id ON household_event_members(new_membership_id, resident_id);
CREATE INDEX idx_household_event_members_resident_id ON household_event_members(resident_id);
