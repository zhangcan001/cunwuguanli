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
- 桌面回归：`tests/p0/native-smoke.mjs` 与 `tests/p9/verify-backup-warning.mjs` 增加隔离的自动计划失败和提示实测。
- 安装自动验收：`scripts/test-release-sandbox.ps1`、`tests/p8/{sandbox-boot.ps1,verify-release.mjs}`。使用本地构建的候选及已知 SHA-256 的原 1.0.0 安装包；编译只用于测试的 NSIS 中断夹具。
- 文档：本报告、[版本说明](release/release-notes.txt)、[备份与恢复手册](release/backup-guide.txt)；P8 原始记录保留。

## 已执行的本地验收

| 检查 | 结果 |
| --- | --- |
| 版本检查和构建 | PASS。版本检查的负例拒绝错误结构、非递增版本和未同步的发布号；TypeScript、Vite、Win7 目标的 Rust debug/release 构建通过。数据库文档检查仍为 63 表、706 列、116 外键、29 种附件归属。 |
| 数据安全回归 | PASS。45 项 Rust 单元测试、2 项格式测试通过。另 1 项测试入口只由父测试作为子进程调用，强制结束未提交 DDL 的子进程后，结构仍为 v2，原记录可读，完整性通过；拒绝未支持的更高结构。 |
| 升级与恢复夹具 | PASS。v1/v2 旧库均生成可验证、可恢复的保护副本；备份路径故障或 v2 合成附件被篡改时，原库 SHA-256 不变且升级被阻止。故障解除后保留原记录与附件。恢复活动标记写入失败时，原数据集仍可重开。 |
| 自动备份回归 | PASS。可复现缺附件导致的失败、899 秒抑制重试、900 秒后可重试、重开处理遗留 pending、故障排除后成功及同日不重复。 |
| NSIS 安装生命周期 | PASS。断网 Windows Sandbox (10.0.19041.7807) 用原 P8 1.0.0 安装包建 v2，替换前中断保留旧 EXE，替换后中断保留新版与降级保护；两种时点均拒绝原 1.0.0 安装包。新版正常安装、首次启动生成 v2 保护备份并打开升级后的数据库，正在运行时拒绝覆盖；卸载保留数据及非安装器文件，重装可打开。 |
| 安装器和 Win7 静态检查 | PASS。NSIS 3.11 构建本地候选，7 个构建文件 SHA-256 一致。独立 EXE 未找到项目已知的高风险 Win7 静态导入（如 combase.dll、WaitOnAddress 和 ProcessPrng），未见外部 VC/UCRT DLL 依赖。这不是 Win7 实机验收。 |
| Windows 桌面回归 | PASS。Win10 / WebView2 158：23 条路由，1280×720 与 1440×900，主流程/历史数据重开、审计修复和备份恢复通过；检测到 0 个非本机 WebView 请求。隔离破坏备份目标目录后，实际备份页提示失败、历史记录正确，修复目录后手动备份成功。日志：`.p0/p9-regression-20261203-154722/native.log`。 |

本地候选源码：`72f612545994ad6bddb1dc5c9cee5e43beb3e6bf`。安装包 SHA-256：`6c798347f67330472a59e3c7d69a3ea49aa4599872581b54e0dbd34816233b5b`；独立 EXE SHA-256：`113d2d54d3b5884e6dca8d7004ea662d05308f3921153c23f0371f71ef973ab3`。两份文件均未签名，未上传。隔离安装证据保存在本地 `.p0/p8-sandbox-20261203-154553/evidence/native-results.json`。

### 复验方式

在开发机按[Win7 兼容补充](windows7-compatibility.md)准备锁定的依赖和原生 Perl，再串行执行：

```powershell
node scripts/release/check-versions.mjs --self-test
python scripts/schema_docs.py --check
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1
# 使用 build-win7.ps1 -Fixture 编译夹具后，可开启 VILLAGE_VERIFY_SYSTEM/REVIEW/P9 运行 native-smoke.mjs。
# 在干净提交上构建候选；测试安装需要可用的 Windows Sandbox 和已核验的原 1.0.0 安装包。
./scripts/package-win7.ps1
Get-Help ./scripts/test-release-sandbox.ps1
```

## 发布边界

不发布正式安装包。Win7 SP1 x64 + WebView2 109 实机、物理打印、不同电脑/Windows 用户的恢复、真实档案及物理断电均为 NOT VERIFIED。进程强制结束不能替代硬件断电测试。直接运行旧 EXE、手工修改注册表或启动新版安装前未关闭已经打开的旧安装程序，或先卸载再运行不识别新版状态的历史安装器，可能绕过新安装器保护；不要用旧程序恢复或打开正式资料。保护备份是同一用户下的本机备份，异地容灾请另存便携备份。若恢复在活动指针发布前中断，可能遗留未启用的加密数据集；不会自动切换或删除旧数据。切勿手动修改活动指针。
