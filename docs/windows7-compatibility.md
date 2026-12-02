# Windows 7 SP1 x64 兼容补充

2026-12-02 确认 Windows 7 x64 为硬性部署目标。此补充更新原资料包中仅列 Win10/11 的平台范围，原 P0 报告保留 Win10 验收记录。Win7 目标已通过交叉编译、已知静态导入检查和 Win10 回归。**Win7 系统上的运行结果仍为 NOT VERIFIED。** P1 等待用户确认。

## 已实施的兼容调整

- 将桌面运行时锁定到 Tauri 2.11.6、Tauri Runtime Wry 2.11.4 和 Wry 0.55.1。2.11 是上游最后一条提供 Win7 兼容路径的系列，2.11.6 包含公开的跨 WebView IPC 修复。保持 React、TypeScript、Rust、SQLCipher、DPAPI 和 AES-256-GCM。 [Tauri 兼容说明](https://github.com/tauri-apps/tauri/issues/12550) · [Tauri 安全公告](https://github.com/tauri-apps/tauri/security/advisories/GHSA-w28w-mhc8-qvjv)
- 使用 Rust 的 `x86_64-win7-windows-msvc` 构建目标和 `build-std`。本地 `ctor 0.8.0` 补丁只为该目标注册同样的 MSVC PE 初始化段，保留原许可证。 [Rust 平台说明](https://doc.rust-lang.org/rustc/platform-support/win7-windows-msvc.html) · [补丁来源](../src-tauri/compat/ctor/PROVENANCE.md)
- `dirs-sys` 通过锁文件选用 `windows-sys 0.59.0`，从 Win7 的 `ole32.dll` 导入 `CoTaskMemFree`。第一次兼容构建中的 `combase.dll` 已移除。前端产物明确以 Edge 109 为目标。 [Windows 绑定说明](https://github.com/microsoft/windows-rs/issues/3808)
- Win7 需要 WebView2 Runtime 109。Microsoft 已停止为该系统更新 WebView2。试取的旧 Fixed CAB 返回 404。一份更新目录中标为 109 的包装器通过微软签名校验，但解包检查显示内含 117，已排除。随后从微软更新服务得到正确的 109.0.1518.140 下层系统载荷，SHA-256 和微软 Authenticode 签名均通过。解包得到同版本运行时。正式分发仍需验证目标机安装及许可。 [Microsoft 兼容公告](https://blogs.windows.com/msedgedev/2022/12/09/microsoft-edge-and-webview2-ending-support-for-windows-7-and-windows-8-8-1/)

## 已执行的检查

| 检查 | 结果 |
| --- | --- |
| `scripts/build-win7.ps1 -Fixture` | PASS。Win10 主机使用 Rust 1.94.1、MSVC 和 SQLCipher 4.10.0 交叉生成 Win7 x64 EXE。 |
| PE 导入检查 | PASS。候选中无 `combase.dll`、`WaitOnAddress`、`WakeByAddress*`、`GetSystemTimePreciseAsFileTime`、`ProcessPrng` 等所查静态导入。后续仍以实际目标系统装载为准。 |
| Win7 目标的 Rust 测试程序在 Win10 运行 | PASS。8 项存储、安全和数据库测试、2 项表格测试均通过。数据库关系和 SQL 迁移脚本未改动。 |
| Win7 目标 EXE 在 Win10 的 WebView2 158 运行 | PASS。隔离目录首建、重开、23 个导航目的地和两种窗口尺寸通过，观察到 0 条外部页面请求。 |
| 普通 SQLite 读取隔离库 | PASS。SQLite 3.45.3 报 `SQLITE_NOTADB`。 |
| 便携验收脚本在 Win10 运行 | PASS。打包的两套测试程序运行完成，隔离窗口打开和关闭了两次。 |
| 从微软载荷解包的 WebView2 109 在 Win10 使用应用本地目录启动 | FAIL。版本和签名校验通过，应用本地运行时的 WebView2 调试端口未就绪。此结果只描述该解包试验。捕获旧运行时日志的追加诊断被执行工具以策略限制拒绝，未获得根因。 |
| Windows 7 SP1 x64 原生加载 WebView2 109、界面和离线安装 | NOT VERIFIED。当前主机为 Win10，无可用 Win7 虚拟机。 |

## 构建与目标系统验收

开发机使用 Windows、VS x64 C++ 工具、Windows SDK、Node.js、原生 Windows Perl 和带 `rust-src` 的 Rust 1.94.1。按 [P0 复验方法](p0-verification.md) 检查资源并串行运行。`build-win7.ps1` 在构建进程内为该实验路径启用 `build-std`，结束时还原环境变量。使用锁文件验证 Rust 依赖。

```powershell
npm ci
cargo fetch --manifest-path src-tauri/Cargo.toml --locked --target x86_64-win7-windows-msvc
$env:OPENSSL_SRC_PERL = '<原生 Windows perl.exe 路径>'
$env:CARGO_TARGET_DIR = '<工作区外的 ASCII 编译缓存路径>'
.\scripts\build-win7.ps1 -Fixture
```

本机 `.p0/Win7-x64-P0.zip` 包含隔离窗口和 Rust 测试程序。需要 Win7 SP1 x64、可用且来源已核实的 WebView2 Runtime 109，以及与候选兼容的 VC++/UCRT。验收时在断网的目标系统解压，用用户可写目录中的合成数据启动 `run-win7-fixture.cmd`。如使用已解包的独立 WebView2 109，可把其目录作为脚本参数。脚本执行 10 项测试并启动窗口两次。确认窗口显示 SQLCipher 4.10.0 和数据库版本 2，核对首建、重开及导航，并记录 WebView2、VC++/UCRT 和 Windows 的实际版本。

**WHY_BLOCKED** 当前无法访问 Win7 系统。**WHAT_IS_KNOWN** 已生成 Win7 x64 候选，已知导入检查和 Win10 回归通过。**MISSING_EVIDENCE** Win7 SP1 本机 WebView2 109 运行证据、加密测试和实际窗口。**CHEAPEST_SAFE_NEXT_STEP** 用现有 Win7 SP1 x64 电脑或授权虚拟机执行合成验收包。正式安装包和真实数据使用待该验证完成。
