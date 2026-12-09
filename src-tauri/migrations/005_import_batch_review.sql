-- 已提交的部分导入：保留脱敏异常，不保留 Excel 原值。
CREATE TABLE import_batch_reviews (
    batch_id TEXT PRIMARY KEY REFERENCES import_batches(id) ON DELETE RESTRICT, -- 原批次
    layout_json TEXT NOT NULL CHECK (json_valid(layout_json)), -- 表头起止行和字段列索引，不含单元格文本
    stable_hmac TEXT NOT NULL CHECK (length(stable_hmac) = 64), -- 表头和已通过行带密钥指纹
    CHECK (json_type(layout_json) = 'object')
) STRICT;

-- 逐条保存异常原表行及补录结果
CREATE TABLE import_batch_issues (
    batch_id TEXT NOT NULL REFERENCES import_batch_reviews(batch_id) ON DELETE RESTRICT, -- 原批次
    source_row INTEGER NOT NULL CHECK (source_row > 0), -- 原始 Excel 行号
    outcome TEXT NOT NULL CHECK (outcome IN ('invalid', 'duplicate')), -- 失败类型
    field_labels TEXT NOT NULL, -- 仅受控字段名
    reason TEXT NOT NULL, -- 仅受控说明
    resolved_by TEXT REFERENCES import_batches(id) ON DELETE RESTRICT, -- 补录批次，撤销后可重新补录
    PRIMARY KEY (batch_id, source_row),
    CHECK (resolved_by IS NULL OR resolved_by <> batch_id)
) STRICT;
CREATE INDEX idx_import_batch_issues_resolved_by ON import_batch_issues(resolved_by);
