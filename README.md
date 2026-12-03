# 村务综合管理系统 V1.0

面向 Windows 的单人离线桌面应用。**Windows 7 SP1 x64 是硬性部署目标。** P8 已生成 V1.0 本地候选，正式发布仍须通过 Win7 原生验收。

## 项目资料

- [原始规格文档](docs/product-spec/文档/README_资料包说明.md) 和 [UI 原图索引](docs/ui-references.md)
- [架构与安全审查](docs/architecture-p0.md)
- [数据库设计与约束](docs/database/设计说明.md)、[ER 图](docs/database/ER图.md)、[完整字段字典](docs/database/字段字典.md)
- [P0 验收报告](docs/p0-acceptance.md) 和 [复验方法](docs/p0-verification.md)
- [P1 人口档案中心验收](docs/p1-acceptance.md)
- [P2 Excel 导入导出验收](docs/p2-acceptance.md)
- [P3 专项业务验收](docs/p3-acceptance.md)
- [P4 集体事务验收](docs/p4-acceptance.md)
- [P5 综合办公验收](docs/p5-acceptance.md)
- [P6 首页及系统工具验收](docs/p6-acceptance.md)
- [P7 系统联调验收](docs/p7-acceptance.md)
- [P8 发布候选验收](docs/p8-acceptance.md)
- [用户手册](docs/release/user-guide.txt)、[备份恢复手册](docs/release/backup-guide.txt)、[V1.0 版本说明](docs/release/release-notes.txt)
- [Windows 7 SP1 x64 兼容补充](docs/windows7-compatibility.md)

## 本地启动

需要 Node.js、Rust x64 MSVC 工具链、Visual Studio C++ Build Tools、Windows SDK、WebView2 和能运行 OpenSSL Configure 的原生 Windows Perl。NPM 和 Cargo 仅在首次获取锁定依赖时需要访问包源。

```powershell
npm ci
$env:CARGO_BUILD_JOBS = '2'
.\node_modules\.bin\tauri.cmd dev
```

应用默认使用 `%LOCALAPPDATA%\VillageManagement`。使用「综合办公 → Excel 导入导出」迁移村民和家庭档案。工作区 `.p0/` 保存合成验证产物，受 Git 忽略。
