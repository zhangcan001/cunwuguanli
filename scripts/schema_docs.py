"""Generate review documents from the SQL migrations. Requires Python 3.12+."""
import argparse
import re
import sqlite3
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SQL_DIR = ROOT / "src-tauri" / "migrations"
DEST = ROOT / "docs" / "database"

GROUPS = {
    "人口档案与字典": """
        residents resident_archive_sequence resident_archive_aliases households household_members resident_events household_events
        household_event_members dict_categories dict_items
    """,
    "民政、党员、妇联与选民": """
        civil_affairs_cases civil_affairs_reviews civil_affairs_support_records
        party_branches party_profiles party_fee_records party_activities party_activity_members
        women_org_members women_service_records women_activities women_activity_members
        election_batches voter_registrations voter_review_records
    """,
    "土地、集体三资、计生卫生与收缴": """
        land_parcels land_contracts homestead_records collective_fund_records collective_vouchers collective_assets
        collective_resources collective_contracts collective_contract_links family_service_records
        health_service_records collection_projects collection_records
    """,
    "治理、工程、会议与公开": """
        governance_areas governance_events governance_event_updates visit_records mediation_cases
        mediation_participants mediation_actions engineering_projects meeting_records
        meeting_participants public_records
    """,
    "综合办公与系统": """
        attachments import_batches import_field_mappings import_batch_changes import_batch_reviews import_batch_issues document_templates
        generated_documents generated_document_outputs custom_ledger_templates custom_ledger_fields
        custom_ledger_records custom_ledger_values reminders operation_logs backup_history
        app_settings print_jobs schema_migrations
    """,
}

TABLE = re.compile(r"^-- ([^\n]+)\nCREATE TABLE (\w+) \(\n(.+?)\n\) STRICT;", re.M | re.S)
FIELD = re.compile(r"^    (\w+) ((?:INTEGER|TEXT|BLOB)(?: .*?)?)(?:,)? -- (.+)$")
OWNER = re.compile(r"^        WHEN '(\w+)' THEN EXISTS", re.M)


def ddl(connection):
    tables = {}
    owners = set()
    for path in sorted(SQL_DIR.glob("*.sql")):
        sql = path.read_text(encoding="utf-8")
        connection.executescript(sql)
        owners.update(OWNER.findall(sql))
        for title, table, body in TABLE.findall(sql):
            if "\n" in title:
                raise ValueError(f"{table} has an invalid table description")
            fields = {}
            rules = []
            for line in body.splitlines():
                match = FIELD.match(line)
                if match:
                    name, declaration, description = match.groups()
                    fields[name] = (declaration, description)
                else:
                    rules.append(line.strip().rstrip(","))
            tables[table] = (title, path.name, fields, rules)
    actual = set(connection.execute("SELECT name FROM sqlite_schema WHERE type='table'"))
    assert actual == {(name,) for name in tables}
    return tables, sorted(owners)


def foreign_keys(connection, table):
    keys = defaultdict(list)
    for fk_id, _, target, column, _, _, _, _ in connection.execute(f"PRAGMA foreign_key_list({table})"):
        keys[(fk_id, target)].append(column)
    return keys


def dictionary(connection, tables):
    text = [
        "# 数据库字段字典",
        "",
        "由 SQL 迁移生成。列表覆盖每张物理表的全部字段。PK 为主键，FK 为外键。"
        "业务关系外键通常采用 RESTRICT，原编号随所属档案删除。默认值和检查条件按实际 SQL 列出。",
        "",
    ]
    for table, (title, path, fields, rules) in tables.items():
        text.extend([
            f"## {table} · {title}", "", f"迁移 `{path}`。", "",
            "| 字段 | 类型 | 必填 | 默认值 | 约束 | 说明 |",
            "| --- | --- | --- | --- | --- | --- |",
        ])
        actual = list(connection.execute(f"PRAGMA table_info({table})"))
        assert set(fields) == {column for _, column, *_ in actual}, table
        for _, name, kind, not_null, default, pk in actual:
            declaration, description = fields[name]
            constraints = re.sub(r"^\w+(?: PRIMARY KEY)?(?: NOT NULL)?", "", declaration, count=1)
            if default is not None:
                marker = re.search(r"\b(?:CHECK|REFERENCES|UNIQUE)\b", constraints)
                constraints = constraints[marker.start():] if marker else ""
            detail = " ".join(x for x in ["PK" if pk else "", constraints.strip()] if x)
            detail = detail.replace("|", r"\|")
            text.append(
                f"| `{name}` | {kind} | {'是' if not_null or pk else '否'} | "
                f"{f'`{default}`' if default is not None else '—'} | "
                f"{f'`{detail}`' if detail else '—'} | {description} |"
            )
        text.append("")
        if rules:
            text.append("表级约束")
            text.append("")
            text.extend(f"- `{rule}`" for rule in rules)
            text.append("")
        indices = connection.execute(f"PRAGMA index_list({table})").fetchall()
        explicit = []
        for _, name, _, origin, _ in reversed(indices):
            if origin == "c":
                statement, = connection.execute("SELECT sql FROM sqlite_schema WHERE name=?", (name,)).fetchone()
                explicit.append(f"- `{statement}`")
        if explicit:
            text.extend(["显式索引", "", *explicit, ""])
    text.extend([
        "## 计算视图 collection_balances", "",
        "包括有效和已归档的收缴记录。当前业务统计需按源记录的归档状态筛选。直接提供 ID、项目、主体、应缴和实缴字段。"
        "`unpaid_cents` 取应缴减实缴与零的较大值。"
        "`payment_status` 根据金额得到 `paid`、`unpaid` 或 `partial`。", "",
    ])
    return "\n".join(text)


def diagram(connection, tables, owners):
    assigned = [table for group in GROUPS.values() for table in group.split()]
    assert len(assigned) == len(tables) and set(assigned) == set(tables)
    text = [
        "# 数据库 ER 图",
        "",
        "按业务域切分以便查阅。跨域目标会在引用方图中重复出现。"
        "关系标签使用引用表的外键字段名，复合外键以加号分隔。"
        "下方归属关系由触发器约束。", "",
    ]
    for title, table_list in GROUPS.items():
        text.extend([f"## {title}", "", "```mermaid", "erDiagram"])
        for table in table_list.split():
            text.append(f"    {table}")
            nullable = {name for _, name, _, not_null, _, pk in connection.execute(f"PRAGMA table_info({table})")
                        if not_null == 0 and pk == 0}
            unique = set()
            for _, index, is_unique, _, partial in connection.execute(f"PRAGMA index_list({table})"):
                if is_unique and not partial:
                    unique.add(tuple(name for _, _, name in connection.execute(f"PRAGMA index_info({index})")))
            for (_, target), columns in sorted(foreign_keys(connection, table).items(),
                                                key=lambda entry: (entry[0][1], entry[1])):
                min_target = "o|" if any(c in nullable for c in columns) else "||"
                max_children = "o|" if tuple(columns) in unique else "o{"
                text.append(f'    {target} {min_target}..{max_children} {table} : "{"+".join(columns)}"')
        text.extend(["```", ""])
    text.extend(["## 附件归属", "", "其中一个主要归属可为空，归属记录可拥有多份附件。插入和换绑时检查目标存在，硬删除受限制。", ""])
    for start in range(0, len(owners), 10):
        text.extend(["```mermaid", "erDiagram"])
        text.extend(f'    {owner} o|..o{{ attachments : "owner_id"' for owner in owners[start:start+10])
        text.extend(["```", ""])
    text.extend([
        "`import_batch_changes`、`operation_logs` 和 `reminders` 的逻辑目标"
        "用于撤销、历史留存与可选导航，由各业务服务校验，并允许审核到已归档的对象。", "",
    ])
    return "\n".join(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare published documents without writing")
    args = parser.parse_args()
    with sqlite3.connect(":memory:") as connection:
        connection.execute("PRAGMA foreign_keys=ON")
        tables, owners = ddl(connection)
        assert connection.execute("PRAGMA foreign_key_check").fetchall() == []
        products = {
            "字段字典.md": dictionary(connection, tables),
            "ER图.md": diagram(connection, tables, owners),
        }
        columns = sum(len(fields) for _, _, fields, _ in tables.values())
        relations = sum(len(foreign_keys(connection, table)) for table in tables)
    for name, content in products.items():
        path = DEST / name
        if args.check:
            assert path.read_text(encoding="utf-8") == content, f"{name} needs regeneration"
        else:
            DEST.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8", newline="\n")
    print(f"{len(tables)} tables, {columns} columns, {relations} SQL foreign keys, "
          f"{len(owners)} attachment owner types")


if __name__ == "__main__":
    main()
