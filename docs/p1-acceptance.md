# P1 人口档案中心验收

**2026-12-02。** P1 功能已实现，Win10 本地回归通过。Windows 7 SP1 x64 是硬性部署目标。候选已构建，Win7 原生运行仍为 **NOT VERIFIED**。本次到 P1 为止。

## 村民档案

- 列表支持按姓名、档案编号、家庭或完整身份证查询，按人口状态和年龄范围筛选，可排序、分页和选择显示列。年龄由出生日期计算。列表和详情中身份证与电话只显示掩码。
- 支持新增、编辑、出生登记、迁入建档及按状态记录迁出、迁入和死亡。建档和修改写入人口变动历史。身份证可空，姓名可重复，电话可共享。身份证格式按 18 位及末位规则校验，使用专用 HMAC 精确搜索和去重。
- 证件和电话分别使用 AES-256-GCM 及绑定档案和字段的附加认证数据。字段密钥、指纹密钥、数据库密钥和附件密钥按不同用途派生。

## 家庭档案

- 支持查询、列表、新增、编辑、查阅成员与历史、调整成员、分户、并户和变更户主。个人与家庭仍通过 `household_members` 关联。没有新增村民小组。
- 变更在一个数据库事务中完成。保存前校验当前成员版本、户主数量、主体唯一性及分并户成员完整性。新旧关系段通过事件成员映射关联。同日变更保留历史。并户后原家庭可查阅，目标家庭接收成员。
- 本次直接使用 P0 表结构，运行数据库版本仍为 2。

## 附件

可给个人或家庭档案添加加密附件、查看列表和明确导出副本。每件上限 **8 MiB**，用于控制桌面 IPC 内存占用。附件读出时检查归属、哈希和认证标签。数据库写入失败时尝试清除未关联密文。异常断电导致的孤立密文清理和明文预览流程仍待后续阶段。

## 验证

| 项目 | 实际结果 |
| --- | --- |
| `npm ci --offline` 和 `scripts/build-win7.ps1 -Fixture` | PASS。锁定的前端依赖、TypeScript/Vite、Win7 x64 候选交叉构建和已知静态导入检查。 |
| `cargo test --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1` | PASS。在 Win10 运行使用 Win7 目标编译出的 12 项测试，0 失败。新增回归涵盖重复证件、保留密文、年龄筛选、过期成员版本和无效分户回滚。 |
| `VILLAGE_VERIFY_POPULATION=1` 启用 `tests/p0/native-smoke.mjs` 的 P1 流程 | PASS。在本机 Win10、WebView2 158 运行候选窗口。实际操作新建两名合成村民、证件精确查询、编辑、创建家庭、加成员、变更户主、分户、并户、附件加密保存及逐字节导出。重开后核对家庭与附件。遍历 23 个导航目的地，观察到 0 条外部页面请求。 |
| `tests/p0/plain-sqlite.py` | PASS。普通 SQLite 3.45.3 读取包含 P1 合成数据的库时返回 `SQLITE_NOTADB`。 |
| `python scripts/schema_docs.py --check`、`cargo fmt --manifest-path src-tauri/Cargo.toml --check` | PASS。数据库设计文档与 SQL 一致，Rust 格式检查通过。 |
| Windows 7 SP1 x64 与 WebView2 109 | NOT VERIFIED。暂无可访问的 Win7 目标环境，无法确认目标机启动、表单、文件选择和下载。 |

桌面复验使用隔离目录 `.p0/p1/`，全部记录和附件均为合成数据。截图及 `native-results.json` 位于该目录。构建和测试已串行执行，未触发远端 CI。数据库 API 复用项目既有 rusqlite 事务与参数化查询。 [rusqlite 上游](https://github.com/rusqlite/rusqlite)

Win7 复验条件见 [Windows 7 兼容补充](windows7-compatibility.md)。后续 P2 的范围是 Excel 导入、映射、预览、去重与批次撤销。
