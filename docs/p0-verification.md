# P0 本地复验方法

先检查可用 RAM、GPU 和正在运行的构建或测试。命令串行执行。测试均使用合成档案、家庭、文书和表格。

```powershell
Get-CimInstance Win32_OperatingSystem | Format-List FreePhysicalMemory
nvidia-smi --query-gpu=memory.used,memory.total,utilization.gpu --format=csv
Get-Process cargo,rustc,MSBuild,cl,nmake,link -ErrorAction SilentlyContinue
```

## 构建和原生测试

准备 Windows x64 MSVC Rust、Visual Studio C++ Build Tools、Windows SDK、WebView2 和可运行 OpenSSL Configure 的原生 Windows Perl。Git 的 MSYS Perl 附带模块不完整。测试使用哈希核验后的原生 Perl 5.44.0，其所需 MinGW DLL 由已安装 Git for Windows 的 `mingw64/bin` 提供。未安装 NASM 时，OpenSSL 构建使用 `no-asm`。

```powershell
npm ci
$env:CARGO_BUILD_JOBS = '2'
$env:OPENSSL_SRC_PERL = '<原生 Windows perl.exe 绝对路径>'
$env:CARGO_TARGET_DIR = '<工作区外的 ASCII 路径，可与本机缓存共用>'
cargo fetch --manifest-path src-tauri/Cargo.toml --locked
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -- --test-threads=1 --nocapture
.\node_modules\.bin\tauri.cmd build --debug --no-bundle --features p0-fixture
```

上面的测试构建可通过环境变量隔离应用目录。日常运行与后续交付构建省略 `p0-fixture`。首次获取依赖后可令 `CARGO_NET_OFFLINE=true` 再构建。运行时无需包源。

## 窗口、DOCX/PDF 和 Three.js

准备本机 Edge、Playwright、Python 包 `python-docx`、`pypdf`、`xlwt==1.3.0`，以及 Poppler 的 `pdftoppm`。Playwright 可使用本机 Codex 依赖包。命令以当前仓库根执行。

```powershell
npm --prefix tests/p0 ci
$env:VILLAGE_PLAYWRIGHT_PACKAGE = '<Playwright 包的绝对路径>'
node tests/p0/native-smoke.mjs "$env:CARGO_TARGET_DIR/debug/village-management.exe" .p0
python tests/p0/fixtures.py build .p0
node tests/p0/browser-probes.mjs .p0
python tests/p0/fixtures.py verify .p0
pdftoppm -r 85 -png .p0/p0-print.pdf .p0/pdf-page
python scripts/schema_docs.py --check
```

原生验证使用当前任务的独立 WebView2 配置和数据库目录。普通 SQLite 独立检查使用 `python tests/p0/plain-sqlite.py <本次运行输出的数据库路径>`。预期 `SQLITE_NOTADB`。浏览器探针由 Playwright 拦截并提供测试文件，窗口应用仅加载嵌入前端资源。页面截图、文书及性能样本写入 `.p0/`。

Excel 测试使用 `fixtures.py` 生成并随仓库保存的合成 BIFF 数据。XLSX、CSV 由 Rust 测试在内存生成和重开。ER 文件改动后可运行 `python scripts/schema_docs.py` 重新生成。
