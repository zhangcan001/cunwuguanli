-- 三资凭证头：保存票面金额，与资金收支明细按凭证号、日期、方向方向核对
CREATE TABLE collective_vouchers (
    id TEXT PRIMARY KEY CHECK (length(id) = 36 AND substr(id,9,1) = '-' AND substr(id,14,1) = '-' AND substr(id,19,1) = '-' AND substr(id,24,1) = '-' AND length(replace(id,'-','')) = 32 AND replace(id,'-','') NOT GLOB '*[^0-9a-f]*'), -- 内部 UUID
    voucher_no TEXT NOT NULL CHECK (length(trim(voucher_no)) > 0 AND length(voucher_no) <= 80), -- 凭证号，保留原大小写
    record_date TEXT NOT NULL CHECK (date(record_date,'+0 days') IS record_date), -- 凭证日期
    direction TEXT NOT NULL CHECK (direction IN ('income', 'expense')), -- 收支方向
    face_amount_cents INTEGER NOT NULL CHECK (face_amount_cents >= 1), -- 票面金额，分
    remarks TEXT, -- 备注
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (created_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',created_at) IS created_at), -- 创建时间 UTC
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) CHECK (updated_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',updated_at) IS updated_at), -- 最后修改时间 UTC
    deleted_at TEXT CHECK (deleted_at IS NULL OR strftime('%Y-%m-%dT%H:%M:%fZ',deleted_at) IS deleted_at) -- 归档时间 UTC
) STRICT;

-- 有效凭证头在同一日期、方向、凭证号下唯一
CREATE UNIQUE INDEX uq_collective_vouchers_active
ON collective_vouchers(voucher_no, record_date, direction)
WHERE deleted_at IS NULL;

CREATE INDEX idx_collective_vouchers_record_date ON collective_vouchers(record_date);
CREATE INDEX idx_collective_vouchers_voucher_no ON collective_vouchers(voucher_no);
