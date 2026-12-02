-- 数据库迁移账本
CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY CHECK (version > 0), -- 按顺序递增的迁移版本
    name TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0), -- 迁移名称
    applied_at TEXT NOT NULL CHECK (applied_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',applied_at) IS applied_at) -- 应用时间 UTC
) STRICT;
