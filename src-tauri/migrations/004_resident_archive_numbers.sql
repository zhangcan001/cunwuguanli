-- 村民档案流水号上界（只增不减）
CREATE TABLE resident_archive_sequence (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1), -- 单行流水号状态
    last_issued INTEGER NOT NULL CHECK (last_issued BETWEEN 0 AND 9999) -- 已使用的最大数字，撤销后不回收
) STRICT;

-- 原档案编号及来源表编号（只用于定位同一村民）
CREATE TABLE resident_archive_aliases (
    alias TEXT PRIMARY KEY NOT NULL CHECK (length(trim(alias)) > 0), -- 原编号，保留原大小写和前导零
    resident_id TEXT NOT NULL REFERENCES residents(id) ON DELETE CASCADE -- 内部村民 ID
) STRICT;

CREATE INDEX idx_resident_archive_aliases_resident ON resident_archive_aliases(resident_id);

-- 已经符合规范的编号原样保留，避免旧表按该编号定位到另一人。
INSERT INTO resident_archive_aliases(alias,resident_id)
SELECT archive_no,id FROM residents
WHERE archive_no NOT GLOB 'LBC-[0-9][0-9][0-9][0-9]' OR archive_no='LBC-0000';

-- 对旧编号按原列表编号顺序稳定重编，跳过已占用的合法编号。
-- NULL（多于 9999 档）会触发 NOT NULL 并回滚整个迁移。
WITH RECURSIVE numbers(n) AS (
    SELECT 1 WHERE EXISTS (SELECT 1 FROM resident_archive_aliases)
    UNION ALL SELECT n+1 FROM numbers WHERE n<9999
), available AS (
    SELECT printf('LBC-%04d',n) AS code, row_number() OVER (ORDER BY n) AS seq
    FROM numbers WHERE NOT EXISTS (SELECT 1 FROM residents WHERE archive_no=printf('LBC-%04d',n))
), legacy AS (
    SELECT r.id,row_number() OVER (ORDER BY r.archive_no,r.id) AS seq
    FROM residents r JOIN resident_archive_aliases a ON a.resident_id=r.id
), renumbered AS MATERIALIZED (
    SELECT legacy.id,available.code FROM legacy LEFT JOIN available USING(seq)
)
UPDATE residents AS r SET archive_no=(SELECT code FROM renumbered WHERE id=r.id)
WHERE id IN (SELECT id FROM renumbered);

INSERT INTO resident_archive_sequence(singleton,last_issued)
SELECT 1,coalesce(max(CAST(substr(archive_no,5) AS INTEGER)),0) FROM residents;
