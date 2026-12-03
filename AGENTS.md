# 村务综合管理系统

- 按 [开发路线图](docs/product-spec/文档/05_开发路线图与阶段任务.md) 一次执行一个阶段。P0 后须等待用户确认方可开始 P1。单 Agent，本地优先。远端 CI 和推送按用户给出的当前阶段授权执行。
- Windows 7 SP1 x64 是硬性验收目标。部署与依赖升级前读取 [Windows 7 兼容补充](docs/windows7-compatibility.md)，用锁定依赖构建，在目标系统复验。
- 业务变更前读取 [PRD](docs/product-spec/文档/01_产品需求规格书_PRD.md) 的对应模块。保留完整业务范围。人口档案只有个人档案和家庭档案，双方通过 `household_members` 关联。村民小组不进入数据结构或界面。
- 村级工程以 [项目资料归档范围](docs/project-archive.md) 为准，替代原 PRD 的施工过程字段和工程统计要求。
- 存储变更前读取 [数据库设计说明](docs/database/设计说明.md)。SQL 迁移是物理结构权威。已应用版本只追加迁移。迁移更新后运行 `python scripts/schema_docs.py` 和 `python scripts/schema_docs.py --check`。
- 安全或集成变更前读取 [架构与安全审查](docs/architecture-p0.md)。沿用 Tauri 2、React、TypeScript、Rust 和经过实测的 SQLCipher。运行默认离线，数据通过受控 Rust Commands 访问。
- 界面变更前读取 [UI 规范](docs/product-spec/文档/04_UI设计规范.md) 与相应 [原图](docs/ui-references.md)。首页按太空舱方案实现，业务页沿用蓝白体系。用组件渲染真实数据。
- 构建和验证按 [本地复验方法](docs/p0-verification.md) 检查资源，串行运行。使用合成或隔离数据。保存实际命令和结果，并将未运行项标为 NOT VERIFIED。发布门槛见 [测试验收标准](docs/product-spec/文档/06_测试验收标准.md)。
