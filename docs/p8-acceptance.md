# P8 发布候选验收报告

2026-12-03。本轮完成村务综合管理系统 V1.0 本地候选。Windows 7 SP1 x64 是正式发布门槛，当前没有该系统的可用验收环境。

## 交付文件

候选保存在工作区 `.p0/p8-rc-20261203-113841/`。安装器和独立 EXE 来自提交 `538e2f527584159072834ee288da1e388db40803`（`INSTALLER_SOURCE_HEAD`）。

| 文件 | 用途 | SHA-256 |
| --- | --- | --- |
| `VillageManagement-1.0.0-x64-Setup.exe` | NSIS 3.11 中文离线安装器，按当前用户安装 | `8C0F96A372DE047D3C31B1071251ACEF20CB5B8CFE83B8B41B48D497B8EDE18C` |
| `VillageManagement.exe` | 直接运行的 x64 EXE | `1BDBB42FB57E20C3EAD6421D1A1FB2A708289A460D51A23D91D7DD95F159C225` |
| [使用说明](release/user-guide.txt)、[备份恢复手册](release/backup-guide.txt)、[版本说明](release/release-notes.txt) | 安装、办公日常操作和异常恢复 | 见 `SHA256SUMS.txt` |
| `third-party-notices.txt` 和 `third-party-source.zip` | 依赖声明和适用的 MPL 对应源代码 | 见 `SHA256SUMS.txt` |
| `test-report.md` | 候选随附的测试报告 | 见 `SHA256SUMS.txt` |
| `build-receipt.json`、`validation-receipt.json` | 构建和验收来源 | 安装包源码与报告提交分别记录 |

两种进入方式在同一 Windows 用户下使用 `%LOCALAPPDATA%\VillageManagement`。安装器程序路径为 `%LOCALAPPDATA%\Programs\VillageManagement`。安装包离线运行，需要事先准备与目标平台匹配的 WebView2 Runtime。Win7 需使用 109；安装器与独立 EXE 的 Authenticode 检查均为 `NotSigned`。

## 实测结果

| 项目 | 结果与证据 |
| --- | --- |
| 发布构建与文件校验 | PASS。TypeScript 类型检查及 Vite 生产构建成功，Rust 以 Win7 x64 目标完成优化构建。7 个构建交付文件的 SHA-256 均已重新计算并与 `SHA256SUMS.txt` 核对。 |
| 原样候选断网启动 | PASS。Windows Sandbox 报告 `10.0.19041.7807`，来宾配置禁用网络、剪贴板和 vGPU。本地提供微软签名的 WebView2 158.0.4370.45。独立 EXE 冷启动、覆盖安装后启动、卸载重装后启动均显示「数据库已打开」，截图显示 SQLCipher 4.10.0 community 和数据库版本 2。新库文件头为密文，生成了本机 DPAPI 密钥文件。 |
| 安装生命周期 | PASS。沙盒以静默模式先登记并安装合成的 0.1.0 安装夹具，再用 1.0.0 Setup 覆盖。注册为 1.0.0，已装 EXE 的哈希等于独立 EXE。旧安装器无法降级，程序运行时覆盖被拒绝，原窗口继续运行。卸载后程序和登记移除，加密库、DPAPI 文件及合成标记哈希一致，程序目录内其他文件保留，重装后同一数据目录成功打开。 |
| 发布前数据库完整性 | PASS。发布源码的万级合成夹具覆盖 10,000 人、5,000 户、10,000 条成员关系及各 1,000 条走访和资金记录。便携备份及恢复校验数据库内容、SQLCipher 页认证和外键。恢复前后跨表记录均为 1,000 条、净额 -500 分、外键违规 0 项，32 份附件解密后与原字节一致。 |
| Rust 与格式回归 | PASS。发布源码在 Win7 x64 目标的隔离夹具配置下通过 38 项 Rust 单元测试和 2 项文件格式集成测试。覆盖 SQLCipher 错密钥、迁移回滚、DPAPI 损坏检测、AES-256-GCM 附件认证、备份恢复和真实 XLS/XLSX/CSV 样本。 |
| 桌面模块回归 | PASS。Win10 隔离夹具通过 23 条路由和 1280×720、1440×900 两组布局。覆盖 P1–P6 和近期修复，包括同名名册、旧工程空金额、主库不可读的应急恢复、损坏备份拒绝导出。检测范围内非本机 WebView 请求为 0。数据库就绪耗时 1,254 ms，重开为 629 ms。 |
| 历史数据复开 | PASS。在开发机同一账户中用发布源码夹具打开 P5 合成库副本。9 个旧文件逐个校验，换程序后可以复开档案、附件及两页归档 PDF。P5 源文件逐个哈希不变，临时文件和非本机 HTTP 请求均为 0。 |
| 数据结构 | PASS。现行迁移和结构文档一致，63 表、706 列、116 外键、29 种附件归属。 |

精确候选的沙盒证据位于 `.p0/p8-sandbox-20261203-114850/evidence/`。其中 `native-results.json` 记录了产物哈希、启动和生命周期结果，另有三个真实窗口截图。最初沙盒尝试的 Node 模块无法从映射目录加载，移至来宾本地后可执行。精确发布构建的 WebView 调试端口未响应，最终以 Windows 窗口、可访问性树、文件和注册表证据完成复验。旧版夹具在精简来宾中缺运行库，最终仅作为已安装版本及有效载荷的覆盖夹具使用。

Rust 和桌面原始日志位于 `.p0/p8-regression-20261203/`，同目录保存夹具哈希、窗口截图和桌面结果。旧数据复开留样位于 `.p0/p7-p8-release-regression-20261203/`。错误密钥或损坏测试产生的 SQLCipher 错误日志属于断言覆盖的拒绝场景，两组 Rust 测试的失败数均为 0。

## 发布阻塞项

- **Win7 SP1 x64 原生验收和目标低配负载为 NOT VERIFIED。** 当前没有可访问的 Win7 实机或虚拟机。Windows 交叉构建、PE 检查与 Win10 验收只能覆盖各自环境。
- **物理打印、生产数据库和真实离线现场操作为 NOT VERIFIED。** 本地验证使用隔离的合成数据。
- 用户现有演示会话与数据未纳入测试。仅生成本地候选，未对外发布或触发远端 CI。

## 构建复验

按 [P0 复验方法](p0-verification.md) 配置 Rust MSVC、Windows SDK、锁定的 Cargo 和 NPM 缓存及原生 Perl。检查 RAM 和显存，在干净提交上串行使用以下命令。

```powershell
$env:CARGO_NET_OFFLINE = 'true'
& ./scripts/package-win7.ps1
python scripts/schema_docs.py --check
```

应用使用 `x86_64-win7-windows-msvc` 与静态 CRT。依赖版本未升级。已通过 `dumpbin /imports` 中本项目已知的 Win7 静态导入检查。另用 `dumpbin /dependents` 确认独立 EXE 无外部 VC/UCRT DLL 依赖。验收脚本和文档在生成二进制后整理，`RUNTIME_CHANGED=NO`。

在已具备 Windows Sandbox 的开发机上，可用 `scripts/test-release-sandbox.ps1` 复验原样候选。传入生成目录、已知哈希的旧版合成 EXE 及微软签名的本机 WebView2 Runtime 目录。脚本只在临时来宾中安装和卸载，元数据及窗口截图输出到工作区 `.p0/p8-sandbox-*/evidence/`。

## Win7 发布验收

1. 在隔离的 Windows 7 SP1 x64 环境中核对两份 EXE 的 SHA-256。离线准备来源可核验的 WebView2 Runtime 109，记录 Windows、WebView2 和显示设备版本。
2. 断网后运行独立 EXE，核对首页能渲染、SQLCipher 4.10.0 和数据库版本 2。切换太空舱动画和低性能模式，验证 1280×720 布局。
3. 建立合成村民、家庭及关联，附上一份小文档。创建并校验本机备份和便携备份。运行 Setup，核对开始菜单及安装信息。关闭程序后再次运行 Setup 验证覆盖升级，卸载并重装后复查档案、关联和附件。
4. 按[备份恢复手册](release/backup-guide.txt)复验正确密码、错误密码、恢复前保护备份、校验后重启启用及重开时的数据。用合成报表生成 PDF，核对预览、纸张和实际出纸。
5. 记录每项 PASS、FAIL 或 NOT VERIFIED，附候选 SHA-256、系统/WebView2 版本和截图。另用隔离夹具完成[目标机性能与降级复验](p6-win7-acceptance.md)。全部硬性项通过后再办理发布。
