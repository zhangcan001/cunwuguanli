# P9 数据安全及发布修复

基线：本地 `master` 与 GitHub `main` 均为 `508c5622e1e7b6b987faf70d2a16c8a77f7ba4e9`，核对时无本地改动、无额外远端提交。只用隔离、合成数据。不进入 P10，不更改界面布局、业务功能、离线架构或已存在的 SQL 迁移。

## 问题与修复

| 问题 | 根因 | 修复 |
| --- | --- | --- |
| 同版本降级 | 原发布候选应用 1.0.0 使用结构 v2，后续 v3 沿用 1.0.0；旧安装器只比较注册表版本。 | 升至 1.0.1，发布版本登记表关联应用版本与数据库结构；构建检查 NPM/锁文件、Cargo/锁文件、Tauri 及 SQL 迁移列表。安装器检查登记、卸载后仍保留的新版安装下限及现有 EXE 版本，先落盘降级屏障再原子替换 EXE。同版本可修复。 |
| 无升级前备份 | 打开旧库后直接调用迁移。 | 持应用数据锁生成加密快照，单独解包核对旧库结构、SQLite/SQLCipher/外键、附件及可迁移性；成功持久化到 `backups/pre-upgrade` 后才允许主库事务写入。迁移后的 SQLite/外键检查通过才提交。备份失败原库不升级；新库不生成保护备份。 |
| 自动备份失败后当天不再尝试 | “当天有记录”把失败、未完成和成功等同；后台错误不提示。 | 只用完成的成功记录（含按计划保留规则正常清理的成功备份）作为当日完成条件。失败间隔 15 分钟，重开可补做，启动标记遗留 pending 记录为中断。备份页显示自动失败提示与历史状态。 |
| 异常退出或恢复切换 | 备份文件、恢复数据集和活动标记需要明确的发布边界。 | 文件同步后用 Windows 支持的原子移位及写穿透语义发布。活动标记最后写，切换前旧库保持原状；恢复不自动覆盖旧库。启动遇到更新结构时拒绝打开和应急覆盖。 |

## 主要修改文件

- 版本与安装：`package.json`、`package-lock.json`、`src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json}`、`scripts/package-win7.ps1`、`scripts/release/{versions.json,check-versions.mjs,notices.mjs,village.nsi}`。
- 存储与界面：`src-tauri/src/{database.rs,storage.rs,main.rs}`、`src-tauri/src/system/{mod.rs,configuration.rs,backup/mod.rs,backup/files.rs,backup/format.rs,backup/tests.rs}`、`src/system/{Backup.tsx,History.tsx,Settings.tsx,model.ts}`。
- 安装自动验收：`scripts/test-release-sandbox.ps1`、`tests/p8/{sandbox-boot.ps1,verify-release.mjs}`。使用本地构建的候选及已知 SHA-256 的原 1.0.0 安装包；编译只用于测试的 NSIS 中断夹具。
- 文档：本报告、[版本说明](release/release-notes.txt)、[备份与恢复手册](release/backup-guide.txt)；P8 原始记录保留。

## 发布边界

不发布正式安装包。Win7 SP1 x64 + WebView2 109 实机、物理打印、不同电脑/Windows 用户的恢复、真实档案及物理断电均为 NOT VERIFIED。进程强制结束不能替代硬件断电测试。直接运行旧 EXE、手工修改注册表或先卸载再运行不识别新版状态的历史安装器，会绕过新安装器保护；不要用旧程序恢复或打开正式资料。保护备份是同一用户下的本机备份，异地容灾请另存便携备份。若恢复在活动指针发布前中断，可能遗留未启用的加密数据集；不会自动切换或删除旧数据。切勿手动修改活动指针。
