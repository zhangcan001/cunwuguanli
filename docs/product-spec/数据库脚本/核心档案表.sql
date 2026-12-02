PRAGMA foreign_keys = ON;

-- 核心档案表起始脚本。正式使用前必须通过 SQLCipher 驱动执行，
-- 并在完整迁移中补充全部业务表、索引和约束。

CREATE TABLE IF NOT EXISTS residents (
    id TEXT PRIMARY KEY,
    archive_no TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    gender TEXT NOT NULL DEFAULT 'unknown',
    birth_date TEXT,
    id_number_enc BLOB,
    id_number_hmac TEXT UNIQUE,
    phone_enc BLOB,
    phone_hmac TEXT,
    hukou_type TEXT,
    hukou_status TEXT,
    registered_address TEXT,
    current_address TEXT,
    residence_status TEXT,
    education_level TEXT,
    occupation TEXT,
    resident_status TEXT NOT NULL DEFAULT 'active',
    remarks TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_residents_name
ON residents(name COLLATE NOCASE);

CREATE INDEX IF NOT EXISTS idx_residents_birth_date
ON residents(birth_date);

CREATE INDEX IF NOT EXISTS idx_residents_status
ON residents(resident_status);

CREATE TABLE IF NOT EXISTS households (
    id TEXT PRIMARY KEY,
    household_no TEXT NOT NULL UNIQUE,
    household_name TEXT NOT NULL,
    address TEXT,
    household_status TEXT NOT NULL DEFAULT 'active',
    remarks TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE TABLE IF NOT EXISTS household_members (
    id TEXT PRIMARY KEY,
    household_id TEXT NOT NULL,
    resident_id TEXT NOT NULL,
    relationship TEXT NOT NULL,
    is_head INTEGER NOT NULL DEFAULT 0 CHECK (is_head IN (0,1)),
    is_current INTEGER NOT NULL DEFAULT 1 CHECK (is_current IN (0,1)),
    start_date TEXT NOT NULL,
    end_date TEXT,
    remarks TEXT,
    created_at TEXT NOT NULL,
    deleted_at TEXT,
    FOREIGN KEY (household_id) REFERENCES households(id) ON DELETE RESTRICT,
    FOREIGN KEY (resident_id) REFERENCES residents(id) ON DELETE RESTRICT
);

-- 一个村民最多只有一个当前家庭
CREATE UNIQUE INDEX IF NOT EXISTS uq_resident_current_household
ON household_members(resident_id)
WHERE is_current = 1 AND deleted_at IS NULL;

-- 一个家庭最多只有一个当前户主
CREATE UNIQUE INDEX IF NOT EXISTS uq_household_current_head
ON household_members(household_id)
WHERE is_current = 1 AND is_head = 1 AND deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_household_members_household
ON household_members(household_id);

CREATE INDEX IF NOT EXISTS idx_household_members_resident
ON household_members(resident_id);

CREATE TABLE IF NOT EXISTS resident_events (
    id TEXT PRIMARY KEY,
    resident_id TEXT NOT NULL,
    event_type TEXT NOT NULL,
    event_date TEXT NOT NULL,
    old_status TEXT,
    new_status TEXT,
    old_address TEXT,
    new_address TEXT,
    source TEXT,
    remarks TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (resident_id) REFERENCES residents(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS household_events (
    id TEXT PRIMARY KEY,
    event_type TEXT NOT NULL,
    old_household_id TEXT,
    new_household_id TEXT,
    event_date TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (old_household_id) REFERENCES households(id) ON DELETE RESTRICT,
    FOREIGN KEY (new_household_id) REFERENCES households(id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_resident_events_resident_date
ON resident_events(resident_id, event_date);

CREATE INDEX IF NOT EXISTS idx_household_events_date
ON household_events(event_date);
