# P6 验收报告｜首页与系统管理

## 首页与系统设置

- 首页按原图实现深空蓝太空舱。中央采用本地 Three.js 场景，包含透明舱、村庄地貌、悬浮底座和扫描环。六张指标卡、全局搜索、快捷操作、待办与三张图表由真实组件呈现。使用原图 01、02 和 07 核对构图与系统管理页面。 [原图索引](ui-references.md)
- 在册人口、有效家庭、集体资产原值、有效合同、工程项目及年度收支净额从 SQLCipher 查询。年龄结构按当前日期计算，未知生日单列。资金按整数分累计，工程进度按已完成项目数计算。
- 动画可单独关闭，此时保留静态 3D。低性能模式、系统减少动态效果、WebGL 初始化失败或上下文丢失时使用本地绘制的 2D。3D 场景按需加载，限制像素比和更新频率，窗口不可见时暂停，在离开首页时释放资源。 [Three.js WebGLRenderer](https://github.com/mrdoob/three.js/blob/r187/src/renderers/WebGLRenderer.js)
- 全局搜索覆盖业务入口和可直接打开的个人、家庭、项目、合同、文书和台账，按姓名、标题或业务编号查询。首页展示临近到期合同、计划完工工程与手工待办。手工待办可完成或忽略。业务提醒随源记录状态变化。
- 系统设置保存机构资料、首页偏好、快捷操作、默认办公纸张和首选打印机。民政字典编辑复用现有字典服务和代码。数据安全区可查看当前加密引擎、DPAPI、本地目录及临时目录。纸张设置用于业务报表，Word 及归档 PDF 保留文书版式。首选打印机显示在打印预览，实际设备由用户在系统打印对话框选择。
- 操作历史分页按日期、模块、动作和结果筛选。导出 XLSX 仅含时间、模块、动作、结果及安全结果码。人口建档、编辑及成员变更补写操作日志。设置、手工待办、备份、校验、恢复和打印请求也写入，继续使用既有日志表。

## 加密备份与恢复

1. 手工备份和计划备份保存在应用的本地备份目录。计划默认每日 02:00，应用在运行时检查，过点启动可补做。默认保留最近 30 个有效版本。新备份通过完整校验后才清理超出保留数量的旧版本。恢复前保护备份可暂超保留数量。
2. 持有进程和数据库写入锁，在完成 WAL 检查点后读取加密数据库。按数据库索引打包所有登记附件，并以现有附件密钥核验密文和原件摘要。数据库、设置、附件和版本清单统一封装。新包完整校验后才出现在可恢复列表。
3. 本机包的独立备份密钥通过当前 Windows 用户的 DPAPI 保护。便携包使用 Argon2id（64 MiB、3 轮、独立随机盐）从密码派生密钥。备份整体由 AES-256-GCM STREAM 顺序认证，包含认证结尾。跨设备恢复时把包内经认证的数据主密钥重新用目标用户 DPAPI 保护。应用未将密码或数据主密钥写入设置、日志或明文文件。 [RustCrypto AES-GCM](https://github.com/RustCrypto/AEADs) · [RustCrypto Argon2](https://github.com/RustCrypto/password-hashes) · [SQLite WAL 检查点](https://sqlite.org/pragma.html#pragma_wal_checkpoint)
4. 恢复先在隔离目录解包并核对数据库密码、SQLite/SQLCipher 完整性、迁移版本、结构、外键和附件，验证通过后另行生成并核验现有数据保护备份。完整数据目录验证后通过同卷原子切换标记在重启时启用。切换前的目录继续保留，本机备份历史在恢复后保留。等待重启期间拒绝向旧数据写入。
5. 备份副本用 Windows 文件对话框选择目标位置，保留已有同名文件。跨设备时使用便携包和独立传递的密码。系统本地目录和备份保留操作不会静默转移到远端。

## 实测结果

**状态：P6 开发机验收通过；Windows 7 SP1 x64 实机验收待完成。** 2026-12-03 在 Windows 10 Pro 10.0.19045 使用全新的隔离数据目录复验。候选为 Win7 x64 构建，实测使用开发机 WebView2 158.0.4370.45 和 SQLCipher 4.10.0 community。

| 验收项 | 实测结果 |
| --- | --- |
| 构建与兼容检查 | PASS。TypeScript、Vite Edge 109 目标构建、锁定依赖的 Win7 x64 构建、已知不兼容 PE 静态导入检查。Three.js 独立分块 535 kB，Vite 提示大于 500 kB，属非阻断告警；弱硬件仍需实测。 |
| Rust 及数据库 | PASS。锁定离线构建的 32 项单元测试、2 项格式集成测试通过。覆盖 SQLCipher 错钥、DPAPI、AES-GCM、缺附件不发布、自动备份与保留、独立数据根换钥恢复、二次切换。普通 SQLite 3.45.3 读取隔离库返回 SQLITE_NOTADB。ER 文档核对 63 张表、706 列、116 个外键、29 种附件归属。 |
| 首页与回退 | PASS。验证真实统计、搜索跳转、待办、动态与静态 3D、低性能 2D、系统减少动画、WebGL 上下文丢失。开发机 RTX 5060 Ti 样本为帧间隔中位 3.8 ms、P95 4.0 ms，不代表目标低配机。 |
| 设置、日志和 PDF | PASS。字典、布局偏好、首选打印机及纸张设置保存。中文 A5 样本用 PyMuPDF 核对为 1 页、148.2 × 209.9 mm，可提取中文。操作历史可筛选失败恢复并导出。 |
| 备份恢复 | PASS。桌面验证手动/自动备份、校验、便携包导出、错密码及篡改拒绝；恢复前有经核验的保护备份，重启前禁止写旧数据，重启后按快照恢复且日志仍在。 |
| 既有业务与离线性 | PASS。P1–P5 同一隔离会话回归；23 条路由，1280×720 / 1440×900，WebView 测得 0 次非本机请求。冷启动 1014 ms，重开 581 ms。 |

验证候选 `village-management.exe` SHA-256：`47E62727CA7872DB0A01535B58BE7FAEB9D1108311ABBBD180359620C80CE4DB`。本地证据保存在受 Git 忽略的 `.p0/p6-closeout-20261203-080831/`，包括 Rust 和桌面日志、PE 导入清单、报告样本和截图。Win7 复验使用同目录的 `Win7-x64-P6-fixture.zip` 及 [实机清单](p6-win7-acceptance.md)。这不是正式安装包。

## 本地复验

按 [P0 本地方法](p0-verification.md) 检查资源、配置原生 Perl、外置 Cargo 编译目录和 Playwright，然后串行运行。

~~~powershell
npm.cmd ls --depth=0 --offline
$env:CARGO_NET_OFFLINE='true'
$env:RUSTC_BOOTSTRAP='1'
$env:CARGO_BUILD_JOBS='2'
$env:CL="$env:CL /D_WIN32_WINNT=0x0601 /DWINVER=0x0601".Trim()
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1
npm.cmd run build
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol
$env:VILLAGE_VERIFY_POPULATION='1'
$env:VILLAGE_VERIFY_SPREADSHEET='1'
$env:VILLAGE_VERIFY_SPECIALTY='1'
$env:VILLAGE_VERIFY_COLLECTIVE='1'
$env:VILLAGE_VERIFY_OFFICE='1'
$env:VILLAGE_VERIFY_SYSTEM='1'
node tests/p0/native-smoke.mjs "$env:CARGO_TARGET_DIR/x86_64-win7-windows-msvc/debug/village-management.exe" .p0/p6-recheck
python scripts/schema_docs.py --check
~~~

## 未验证事项与边界

| 项目 | 状态与复验条件 |
| --- | --- |
| Win7 SP1 x64 原生安装与运行 | NOT VERIFIED。暂无可访问的 Win7 系统。需要以锁定的 WebView2 109 复验 3D 和 2D、原生文件对话框、数据保护、打印。 |
| 不同 Windows 账户及物理机器迁移 | NOT VERIFIED。便携测试跨越两个独立数据根和不同数据主密钥，同一台开发机使用同一 Windows 用户。需要两台 Windows 设备或两个可用账户复验。 |
| 业务数据量与弱硬件 | NOT VERIFIED。使用合成业务，不代表正式数据量、目标显卡、较大附件库、长期运行或临界磁盘空间表现。恢复保留上一代目录，需要为备份与解包预留本地空间。 |
| 打印驱动及实体出纸 | NOT VERIFIED。本机已核对报告纸张及打印任务路径。实体设备、系统对话框选择和实际出纸需在目标机验收。 |
| 文件选择对话框 | NOT VERIFIED。桌面自动化对文件选择使用构建夹具中的隔离文件路径，复制、验证和恢复使用应用原生后端。需要人工复核实际对话框。 |

本轮止于 P6，P7 待用户确认。

## 后续审查修复复验

在 `cee7a21` 基线上修复了主库不可读时的恢复、损坏备份保留与导出、可辨别同名名册导入，以及旧工程缺金额时的编辑。数据目录锁持续覆盖应急恢复。应用可以独立校验本机或便携备份，保留原目录，重开后启用恢复的数据。

- 38 项 Rust 单元测试和 2 项表格格式测试通过。Win7 x64 候选通过已知静态导入检查。格式和数据库结构文档检查通过。
- Windows 10 隔离桌面验证了具备不同身份证与档案编号的同名记录分别建档，旧工程仅改名称并保留空金额，损坏包退出保留名额并拒绝导出。移走夹具主库的 DPAPI 文件后，应急恢复成功重开两条合成档案。原库和留存的密钥文件逐字节一致。
- P1–P6 桌面回归和 P7 的 P5 旧库副本复开通过。旧库及 7 份附件可查阅，9 个来源文件哈希保持一致。隔离测试候选 SHA-256 为 `B14DBF7494CCCFB8D1F961D3089E6D32BF4D33904A08D9B445868C0609EDB733`。
- 按上节配置工具链，将 `VILLAGE_VERIFY_SYSTEM` 和 `VILLAGE_VERIFY_REVIEW` 设为 `1`，使用修复候选运行 `tests/p0/native-smoke.mjs`。本次复验证据位于 Git 忽略目录 `.p0/review-fixes-final-20261203-111329/`，承载专项用例的是 `tests/p7/verify-review-fixes.mjs`。
- Windows 7 SP1 x64 实机与 WebView2 109 仍待验收。
