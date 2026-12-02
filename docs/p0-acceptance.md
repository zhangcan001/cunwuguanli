# 村务综合管理系统 V1.0 · P0 验收报告

日期 **2026-12-02**。结论 **P0 本地验收通过，停在 P1 开始前**。原型、迁移和安全测试全部使用合成数据。

## 工作区检查

开始时本地 `master` 没有提交或远端，工作区只有 Git 元数据和开发资料包。未发现已有应用、构建脚本或数据库。本次在当前仓库初始化唯一的桌面项目，保留原始资料包。交付在 `master` 建立一笔本地 P0 检查点。远端 CI 和推送均未执行。

环境为 Windows 10 专业版 x64（19045）、WebView2 158.0.4370.45、MSVC C++ Build Tools、Rust 1.94.1、Node.js 24.14.0、npm 11.9.0、RTX 5060 Ti 16 GiB。正式验证前观察到可用物理内存约 19–19.5 GiB，GPU 显存已用约 1.6–1.8 GiB。构建限 2 个 Cargo 任务，测试线程为 1，构建和测试逐个执行。

## 资料整理和 UI

- 完整阅读 9 份 Markdown、资料清单和核心 SQL，逐张查看 7 张 PNG。每张图片大小及 SHA-256 匹配原清单。规格副本、清单和起始 SQL 与原件逐字节一致。查看 [规格文档](product-spec/文档/README_资料包说明.md) 和 [UI 原图索引](ui-references.md)。
- 首页基础壳保留深空蓝和中央舱体组件，业务模块为蓝白布局。原生测试遍历 23 个导航目的地，核对 1280×720 和 1440×900，并确认状态标签各占一行。屏幕上的 SQLCipher 版本和数据库版本来自 Rust。
- 原图 02 是 P6 太空舱首页的主要布局参考。第五批综合办公无独立原图，按文字规范在相应阶段补充。P0 只交付路由、共享布局、状态组件和图形探针，全部已确认模块保留。

## 架构审查

采用 Tauri 2.13、React 19.3.1、TypeScript 5.9.3、Vite 7.3.8 和 Rust。生产资源随应用构建，脚本和样式本地提供，IPC 只暴露存储状态。本地数据目录、首建暂存、工作区锁和密钥保护均由 Rust 实现。审查记录包含选型、上游复用和风险。见 [P0 架构与安全审查](architecture-p0.md)。

## ER 图、字段字典和迁移

- 交付 **63 张表、706 个字段、116 条外键、29 种通用附件归属**，以及 1 个收缴计算视图。8 张 Mermaid 图均通过解析和渲染。字段字典逐列列出数据类型、必填、默认值、字段约束和说明，各表附带表级约束与显式索引。见 [ER 图](database/ER图.md)、[字段字典](database/字段字典.md) 和 [业务设计说明](database/设计说明.md)。
- `000_ledger.sql`、`001_core.sql` 和 `002_business.sql` 建立迁移账本、核心档案和各业务域结构。迁移与账本更新同事务完成，遇到未知版本停止打开。
- SQLCipher 合成测试覆盖同名档案、身份证可空和指纹唯一、共享电话指纹、排他个人或家庭主体、金额整数分、选民登记唯一、附件归属、台账类型和外键。分户、并户、变更户主场景留存 6 段关系、3 条事件和 4 条事件成员映射，拒绝无效日期、缺失父记录及当前或历史重叠。P1 将在业务事务提交前保证每个有成员的有效家庭恰有一个户主。
- 加密版本 001 数据库重新打开后升级到 002，保留档案。故意失败的迁移回滚表结构及版本，失败后可重跑。未来版本被拒绝。

## Windows 构建和离线启动检查

**PASS。** `npm run build` 通过 TypeScript 和 Vite。Tauri 本地原生构建成功，在 Windows 10 的 WebView2 中加载嵌入的前端资源并打开隔离数据目录。

最终窗口冒烟测试中，首次启动至加密状态可读为 **624 ms**，同一目录重开为 **492 ms**。单次本机样本包含测试观测开销。命令以独立 WebView2 配置运行，阻断外部 WebView 请求并监测页面访问，观察到 **0 条外部页面请求**。整机断网、其他操作系统进程流量和 WebView2 自有服务未纳入此测量。

## SQLCipher 检查

**PASS。** 运行时返回 SQLCipher **4.10.0 community**。Rust 测试以正确密钥创建、写入、关闭并重开，验证写入值、SQLite `integrity_check` 和 SQLCipher `cipher_integrity_check`。数据库头与普通 SQLite 不同，测试文本未出现在文件字节中。缺失密钥以及错误密钥均无法读表。错误密钥对应日志中的首页 HMAC 失败是预期证据。

独立运行的普通 Python SQLite **3.45.3** 对关闭后的原生窗口数据库只读尝试，返回 **`SQLITE_NOTADB`**。隔离库文件为 1,753,088 字节。

## DPAPI 检查

**PASS。** 实际调用 Windows 当前用户范围 DPAPI 保护随机主密钥，同用户解封逐字节一致，篡改后拒绝解封。数据库与附件子密钥不同。测试确认同一数据目录并发实例被拒绝，正常结束后可重开，已有库丢失主密钥文件时保留数据库并拒绝创建替换密钥。跨账号和跨设备恢复未验证。

## AES-256-GCM 检查

**PASS。** 随机 nonce、密文和认证标签实际生成，原文往返一致。重复加密的样本使用不同 nonce，错误附加数据拒绝认证。篡改附件首先被 SHA-256 拒绝，测试重算外层哈希后仍被 GCM 标签校验拒绝。附件仅在内存解封，密文落盘。P0 内部服务的单附件限额为 32 MiB。

## Word / PDF 检查

**PASS，技术方案验证。** Docxtemplater 3.71.1 和 PizZip 3.3.0 填充两个合成证明，包含分布在两个 XML 文本段内的占位符。保留两个表格、22 pt 标题和显式分页。用 docx-preview 0.3.7 在本机 Edge 渲染，并逐页检查。不涉及真实姓名或证件。

同一预览内容生成 **2 页 A4 PDF**。两页均可提取正确的中文和档案编号，嵌入微软雅黑常规、粗体及 Cambria 字体子集。Poppler 栅格化后逐页检查，表格和文字可读。Microsoft Word 原生打开、复杂模板分页、WebView2 原生打印接口和物理打印机在 P5 验证。

## Excel 检查

**PASS，技术方案验证。** Rust Calamine 0.39.0 读取真实 BIFF XLS 的两个工作表，保留中文表头、前导零和小数。rust_xlsxwriter 0.105.0 写入两个 XLSX 工作表并用 Calamine 重读，区分以等号开头的文本和公式缓存值。Rust `csv` 1.4.0 验证 UTF-8 BOM、引号、逗号及多行内容。实际用户表格、旧式编码、复杂日期公式和导入撤销业务在 P2 验证。

## Three.js 检查

**PASS，本机图形探针。** Three.js 0.187.0 在本机 Edge 使用 WebGL 2、ANGLE D3D11 和 RTX 5060 Ti 绘制简化舱体。1040×585、7 次绘制、5,648 三角形，120 个稳定阶段动画间隔样本的中位数为 **3.8 ms**，P95 为 **3.9 ms**。手动 2D、系统减少动态效果、WebGL 初始化不可用和运行中上下文丢失四种路径均进入 2D，未保留画布。此数据为探针的申请帧间隔，普通办公机、完整首页和显存归因在 P6 验收。

## 测试命令与证据

| 命令 | 结果 |
| --- | --- |
| `npm run build` | PASS，类型检查和静态前端产物构建 |
| `.\node_modules\.bin\tauri.cmd build --debug --no-bundle --features p0-fixture` | PASS，本机开发型 EXE，首次成功编译 5 分 24 秒，最终修订增量构建 6.95 秒 |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -- --test-threads=1 --nocapture` | PASS，8 个存储、安全和数据库测试、2 个表格格式测试，0 失败、0 忽略 |
| `node tests/p0/native-smoke.mjs <隔离验证 EXE> .p0` | PASS，首建、重开、23 个目的地、两种窗口大小、禁止外部请求 |
| `python tests/p0/plain-sqlite.py <验证库>` | PASS，普通 SQLite 返回 `SQLITE_NOTADB` |
| `python tests/p0/fixtures.py build .p0` | PASS，生成合成 DOCX 模板和真实 BIFF XLS |
| `node tests/p0/browser-probes.mjs .p0` | PASS，DOCX、PDF 生成、8 张 ER 图渲染、Three.js 与 2D 降级 |
| `python tests/p0/fixtures.py verify .p0`，`pdftoppm -r 85 -png .p0/p0-print.pdf .p0/pdf-page` | PASS，两页 A4、中文文本和内嵌字体检查、两页栅格化并逐页查看 |
| `python scripts/schema_docs.py --check` | PASS，从 SQL 重算的字段、外键、索引和 ER 图与交付文件一致 |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --check`、`git diff --cached --check` | PASS，Rust 格式与拟提交空白检查 |

初始构建失败已逐项定位。Tauri 类型声明需要 `ESNext.Disposable`，已加到 TypeScript 编译库配置。Git MSYS Perl 缺模块，独立原生 Perl 还需要 MinGW DLL，最终通过明确的工具路径解决。最终 UI 快照复查时，原断言把 CSS Grid 行高误当文字行数，已改用实际文字矩形并复验。复现命令和依赖位置见 [本地复验方法](p0-verification.md)。

本机合成产物位于工作区 `.p0/`，包括 `native-results.json`、窗口截图、`filled.docx`、`p0-print.pdf`、分页截图、`three-metrics.json` 和 ER 图 SVG。它们由复验命令重建，Git 检查点保存的是源码、合成 XLS 样本和脚本。

## 交付文件

```text
AGENTS.md / README.md                        阶段、运行入口和开发约束
村务综合管理系统_V1.0_开发资料包/             原始资料与 7 张原图
docs/
  product-spec/                              规格文档、清单和起始 SQL 的原样副本
  architecture-p0.md / ui-references.md      技术审查和视觉索引
  database/                                  ER 图、字段字典、设计说明
  p0-verification.md / p0-acceptance.md       复验方法和验收结论
src/                                        React 导航、布局、共享面板和状态
src-tauri/
  migrations/                                SQL 表结构、约束、触发器、索引和视图
  src/                                       Windows 本地目录、DPAPI、SQLCipher、附件和测试
  tests/spreadsheet_formats.rs                Excel / CSV 合成验证
scripts/schema_docs.py                       从 SQL 生成并校验设计文档
tests/p0/                                   原生窗口、DOCX/PDF、普通 SQLite、3D / 2D 探针和合成样本
```

根目录包含 Vite、TypeScript、NPM 构建配置，Tauri 目录包含 Rust/Cargo 和 Tauri 配置及窗口图标。依赖由锁文件固定。Git 保留资料包的原始字节。

## 风险和未完成事项

| 状态 | 项目 | 后续验证 |
| --- | --- | --- |
| NOT VERIFIED | Windows 11、全新机器和安装包 | P7/P8 验证离线 WebView2 安装、升级、卸载、签名及正式包 |
| NOT VERIFIED | DPAPI 跨用户、跨设备、密钥轮换、便携恢复 | P6 用隔离 Windows 环境验证整体加密备份、附件一致性、异常恢复和保留策略 |
| NOT VERIFIED | Windows 文件预览的临时文件回收、32 MiB 以上附件 | 在附件业务接入时核定上限，验证安全预览及异常清理 |
| NOT VERIFIED | Word/Excel 原生客户端、WebView2 文件打印和物理输出 | P2/P5 用目标设备与真实格式副本验证 |
| NOT VERIFIED | 普通办公机 3D 帧率、显存、真实统计和长时间运行 | P6/P7 做代表设备及真实规模验证 |
| 尚未实施 | 村民与家庭业务、导入、专项和集体事务、综合办公、成品首页、设置、备份恢复 | 按 P1–P8 路线推进，各阶段独立验收 |

## P1 待确认计划

收到确认后，先接入人口与家庭字典、档案编号和居民敏感字段处理。随后实现个人与家庭的查询、新增、编辑和详情，用同一套事务实现成员调整、分户、并户、户主变更与历史。最后接入附件关联，验证同名、身份证去重、缺失字段、事务回滚、脱敏以及家庭历史的完整性。
