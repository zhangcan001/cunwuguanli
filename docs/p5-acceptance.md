
# P5 验收报告｜综合办公

查询统计、档案资料中心、证明及文书、打印中心和自定义台账已接入现有加密数据库。数据库结构维持版本 2。日常操作在本机运行。

## 使用范围

| 模块 | 已实现 |
| --- | --- |
| 查询统计 | 12 个业务统计范围，按适用的期间和维度分组。统计可下载 XLSX 或 Word，也可预览、生成 PDF 和打印。资金净额按整数分精确汇总，地块面积按千分之一平方米汇总。 |
| 档案资料中心 | 检索业务附件、模板、文书生成件和台账附件。支持内容预览、下载和跳转到归属档案。文本、常用位图、DOCX 和 PDF 使用对应预览；其他格式提供下载。 |
| 证明及文书 | 上传并保存 DOCX 模板版本，识别普通变量，配置手填或档案来源。支持个人和家庭自动填充，生成前检查必填值，可修改填充文字。Word/PDF 生成件在同一事务归档，原模板保留。 |
| 打印中心 | 文书、统计、台账和既有业务打印预览通过本机打印请求接口登记。已归档 PDF 可以打开并打印所有页面。状态表示应用已发起请求。打印设备和份数由系统对话框选择。 |
| 自定义台账 | 模板版本及 10 种字段类型，支持必填、单选、多选、布尔、附件、记录编辑、归档、过滤、统计和 XLSX 导出。旧记录继续使用原模板版本。 |

## 文档与数据保护

- 模板限 8 MiB、40 个普通变量和 26 MiB 展开内容。拒绝外部关系、宏、活动内容、嵌入字体、动态域及 SVG。个人和家庭来源使用现有档案，当前户主由家庭成员关系确定。
- 使用 P0 已验证的 Docxtemplater 3.71.1、PizZip 3.3.0 和 docx-preview 0.3.7。包版本锁定。Word 转换与预览共用同一填充成品。中文字体实际表现取决于本机可用字体。 [Docxtemplater](https://github.com/open-xml-templating/docxtemplater) · [PizZip](https://github.com/open-xml-templating/pizzip) · [docx-preview](https://github.com/VolodymyrBaydalka/docxjs)
- PDF 由本机 WebView2 的 PrintToPdfStream 生成，使用隔离的 A4 内容区。PDF 先返回内存，可再次预览并保存为 AES-256-GCM 加密附件。原生 PDF 和文书归档流程不会创建应用明文临时文件。 [Microsoft WebView2 PrintToPdfStream](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_16#printtopdfstream) · [Tauri Windows WebView 访问](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri/src/webview/webview_window.rs)
- PDF 逐页预览使用 PDF.js 4.10.38 的 legacy 构建和本地 Worker。渲染禁用动态代码、XFA 和交互批注，应用 CSP 将 Worker 和 IPC 限制在本地。该版 legacy 构建的浏览器目标含 Chrome 103，微软发布说明列出 Runtime 109 已提供 PrintToPdfStream。目标系统的实际验证见未验证事项。 [PDF.js 4.10.38 构建目标](https://github.com/mozilla/pdf.js/blob/v4.10.38/gulpfile.mjs) · [WebView2 Runtime 109 发布说明](https://learn.microsoft.com/en-us/microsoft-edge/webview2/release-notes/sdk/1-0-1518-46)
- 文书归档中的两个生成件和主记录一起提交。附件保存后如果数据库写入失败，相关加密文件会清理，已有材料保留。台账附件和数字类型由 Rust 校验，金额和小数的汇总不经浮点数计算。用户主动下载的副本以所选文件格式保存。

## 验收记录

2026-12-03 在 Windows 10 专业版 10.0.19045 完成本地验收。桌面应用使用 WebView2 158.0.4370.45 和 SQLCipher 4.10.0 community，运行数据为新建隔离目录中的合成档案。下表的 PASS 指该环境下所列的验证。

| 验收项 | 实际结果 |
| --- | --- |
| 离线安装和构建 | PASS。锁定 npm 依赖从本机缓存安装。TypeScript 类型检查、Vite Edge 109 目标构建、P5 Win7 x64 测试候选及已知不兼容 PE 静态导入检查通过。 |
| Rust 与格式测试 | PASS。28 个单元测试和 2 个表格格式集成测试通过。覆盖 SQLCipher 错钥、DPAPI 篡改、AES-256-GCM 认证、档案关联、非法模板、台账字段约束、文书和台账的部分写入回滚。 |
| 查询统计 | PASS。12 个统计范围的 SQL 与字典测试通过。桌面合成数据按期间和支出类别筛选，资金净额为 -20.02 元，页面、Word、XLSX 三处数值一致。 |
| Word 与 PDF | PASS。桌面端检查拆分在两个文本段的变量、个人档案自动填充、缺少必填值的提示、中文换行和显式分页。用 python-docx、pypdf、PyMuPDF 独立检查生成件。PDF 恰为 2 张 A4，包含两页预期中文、编号和字体资源。独立渲染逐页复核字形和版式。桌面预览的两页画布均有内容，重启后可重新打开归档 PDF。 |
| 打印请求 | PASS。测试替身验证 Word 预览调用本机打印入口。重启后从 PDF 历史预览发起打印时，送入打印页面的两张图均已解码，两条请求历史均可查询。 |
| 档案与台账 | PASS。资料中心按类别与文件名检索，合成明文预览一致，可跳到对应台账及工程记录。台账的 -12.34 元、3.000001、否和两个选项在页面及导出的 XLSX 一致。版本升级后仍可读取原版本记录。模板源文件未改变，附件采用加密封装，应用明文临时目录为空。 |
| 既有业务回归与离线性 | PASS。P1–P4 筛查与 P5 在同一隔离桌面会话运行。23 条路由在 1280×720 和 1440×900 验证，WebView 测得 0 次非本机请求。冷启动 703 ms，重启 449 ms。 |
| 数据库及文档一致性 | PASS。ER 图与字段字典检查报告 63 张表、706 列、116 个外键和 29 种附件归属。 |

测试候选 `village-management.exe` 的 SHA-256 为 `419FD91C9D75285155573C1C88DA6FFCD80D701D9C462B4743004F0DC2921AC7`。

### 复验命令

按 [P0 本地方法](p0-verification.md) 配置工具链和隔离环境，确认资源并串行运行。

~~~powershell
npm ci --offline
$env:RUSTC_BOOTSTRAP = '1'
$env:CARGO_NET_OFFLINE = 'true'
$env:CARGO_BUILD_JOBS = '2'
$env:CL = "$env:CL /D_WIN32_WINNT=0x0601 /DWINVER=0x0601".Trim()
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1
.\scripts\build-win7.ps1 -Fixture
$env:VILLAGE_VERIFY_POPULATION = '1'
$env:VILLAGE_VERIFY_SPREADSHEET = '1'
$env:VILLAGE_VERIFY_SPECIALTY = '1'
$env:VILLAGE_VERIFY_COLLECTIVE = '1'
$env:VILLAGE_VERIFY_OFFICE = '1'
node tests/p0/native-smoke.mjs "$env:CARGO_TARGET_DIR/x86_64-win7-windows-msvc/debug/village-management.exe" .p0/p5
python scripts/schema_docs.py --check
~~~

本地合成文书、工作簿、桌面报告和逐页 PDF 验证截图保存在受 Git 忽略的 `.p0/p5/`。本次桌面会话为 `native-3Uxpon`，报告为 `native-results.json`。

## 未验证事项

| 项目 | 状态与复验条件 |
| --- | --- |
| Windows 7 SP1 x64 原生运行 | NOT VERIFIED。暂无可用目标系统。已生成 Win7 x64 候选，PE 导入检查通过。在可用的目标系统上用 WebView2 109 复验渲染、PDF 流和打印请求。 |
| 实体打印与打印机驱动 | NOT VERIFIED。已验证桌面应用预览和本地请求记录，使用测试替身验证系统入口调用。实际系统打印对话框、设备出纸和取消状态需要实机采证。 |
| 用户正式 Word 模板 | NOT VERIFIED。验证使用了合成中文文书。实际 Word 版本、用户字体、复杂页眉页脚、长表和既有模板版式需用授权副本复验。 |
| 外部 PDF 版式兼容 | NOT VERIFIED。已实测应用生成的中文 A4 PDF。带交互表单、批注、密码或特殊字体的外部 PDF 需要在授权样本上复验。 |
| 真实业务表格和生产规模 | NOT VERIFIED。测试使用隔离合成记录。需要以脱敏样本核对列、精度和迁移结果。 |

**WHY_BLOCKED** 当前没有可访问的 Win7 SP1 x64 环境。**WHAT_IS_KNOWN** 本阶段 Win7 x64 候选已构建，在开发机通过桌面和产物验证。**MISSING_EVIDENCE** 目标系统加载、中文预览、PDF 生成及实际打印的记录。**CHEAPEST_SAFE_NEXT_STEP** 用可用的目标系统和 WebView2 109 运行隔离候选及相同合成样本。 [Windows 7 兼容补充](windows7-compatibility.md)

本轮止于 P5，P6 待用户确认。
