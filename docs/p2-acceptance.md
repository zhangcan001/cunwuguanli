
# P2 验收报告｜Excel 导入和数据迁移

P2 在「综合办公 → Excel 导入导出」提供村民个人档案和家庭档案的导入、批次核对与导出。使用原有 P1 档案写入和敏感字段规则，SQLCipher 结构仍为版本 2。专项目标表随 P3、P4 业务实现接入。自定义台账建模归 P5。

## 如何使用

1. 选择档案类型、源文件和工作表。首个非空行用作表头。编号、身份证和联系电话在 Excel 中须以文本保存，才能保留全部数字和前导零。CSV 使用 UTF-8，可带 BOM。
2. 核对自动映射，补齐手动映射。常用映射可另存为本地模板，适用于目标档案类型和表头顺序一致的工作表。空白列值或未映射字段在更新时保留原值。
3. 生成预览，查看源行号以及新增、更新、无变化、疑似重复和异常。身份证和电话的值保持隐藏。疑似重复或异常需修正后重新预览。可在个人档案中先核对或建立确为不同人员的同名档案，再用已确认的档案编号导入。
4. 确认导入。提交前会重新核对文件、映射和档案版本。更新原档案前保留认证加密快照，整个批次在同一事务提交。读取、核对和写入阶段有进度提示，取消请求在事务完成前生效。
5. 在批次列表查看结果或确认撤销。撤销新增只适用于由该批次创建且无后续修改、关联或附件的档案，更新则恢复导入前的值。任何目标或关联不符都会回滚撤销事务并保留整批现状。
6. 导出可选择列，按档案编号或名称筛选。生成的 XLSX 是用户主动下载的明文副本。结构化身份证和联系电话列不可导出，编号及类似公式的文本按字符串写入。

## 实现与边界

- XLSX 流式读取单元格及公式状态，避免把稀疏坐标展开成超大矩阵。XLS 沿用 Calamine 的 BIFF 工作簿读取。映射到业务字段的 Excel 公式、错误值或不支持的单元格类型会提示异常。出生日期支持 Excel 日期及约定的日期文本。
- 限额为单文件 8 MiB、XLSX 部件申报展开大小合计 48 MiB、工作簿 64 张表、单张表 5,000 个数据行及 80 列。对于 Excel，空白与表头使用实际工作表坐标，超出 5,001 行的非空单元格也会被拒绝。单次 XLSX 导出最多 10,000 条。
- 个人档案按编号或证件 HMAC 核对。同名仅用于提示潜在重复，编号与身份证冲突或命中已归档记录会阻止提交。家庭按家庭编号核对。家庭导入保存家庭基本资料，成员关系由现有 P1 流程通过 household_members 维护。
- 导入读取用户选择的文件并在本机 IPC 解析，源文件只读。操作历史仅保存动作、结果、业务类型和批次标识。批次库保存文件基本名、工作表、来源 SHA-256、计数、时间和 AES-256-GCM 变更快照。撤销比较档案内容及其外键关联和附件，发现之后的变化时拒绝覆盖。
- 复用 P0 锁定的 Calamine 0.39.0、csv 1.4.0、rust_xlsxwriter 0.105.0，以及已有的 ZIP 9.9.0 传递依赖。表格格式读写通过这些库实现。列映射、重复判定和事务调用本项目档案规则。进度使用 Tauri IPC Channel。 [Calamine 源码](https://github.com/tafia/calamine) · [csv 源码](https://github.com/BurntSushi/rust-csv) · [rust_xlsxwriter 文件写入示例](https://github.com/jmcnamara/rust_xlsxwriter/blob/main/examples/doc_workbook_save_to_writer.rs) · [ZIP 源码](https://github.com/zip-rs/zip2) · [Tauri 调用文档](https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/develop/calling-rust.mdx)

## 验收结果

本地复验日期为 2026 年 12 月 2 日，宿主系统为 Windows 10 专业版 19045。桌面测试使用独立数据目录、SQLCipher 4.10.0 community 和 WebView2 158.0.4370.45。

| 检查 | 命令与实际结果 |
| --- | --- |
| Rust 与格式回归 | `cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1`。17 个单元测试和 2 个格式集成测试通过。覆盖身份碰撞、日期与数据类型、稀疏 XLSX、过期预览、中途失败回滚、取消批次、加密快照、敏感值恢复、关联变动阻止撤销及导出内容。错误密钥用例按预期触发 SQLCipher HMAC 校验失败。 |
| 前端和 Win7 x64 候选 | `scripts/build-win7.ps1 -Fixture`。通过 TypeScript、Vite、Win7 目标编译和已知高版本 Windows API 的 PE 导入检查。夹具可执行文件 SHA-256 为 `7c19b19e15a8d84cd47e84dd0e658c89c7b1ee1319cef62017db3e18d51be05e`。 |
| Windows 10 桌面 | `tests/p0/native-smoke.mjs` 配合 `VILLAGE_VERIFY_POPULATION=1`、`VILLAGE_VERIFY_SPREADSHEET=1`。通过 XLS 工作表切换、CSV 手动映射和模板复用、证件脱敏、冲突与异常筛选、5,000 行任务取消、XLSX 下载、家庭资料导入、批次撤销及重启后状态核对。23 个路由可打开。P1 档案、家庭和附件回归通过。1280×720 与 1440×900 的预览表无横向溢出。 |
| 原文件和离线表现 | 测试对照 CSV 和原 P0 XLS 的文件字节，结果一致。夹具的应用临时目录为空，桌面测试期间捕获到 0 个非本机 WebView 请求。 |
| 下载的 XLSX 内容 | 独立使用 openpyxl 打开桌面实际下载的文件。按编号过滤后仅有 1 条记录，3 个自选列。编号 `00027` 的前导零完整，XLSX 包中未找到测试身份证或联系电话。 |
| 数据库文档 | `python scripts/schema_docs.py --check` 通过。63 张表、706 个字段、116 条 SQL 外键、29 种附件归属类型。 |

在本地相同工具链下按 [P0 复验方法](p0-verification.md) 配置原生 Perl、Rust target、VC Build Tools 和 Playwright。以 `scripts/build-win7.ps1 -Fixture` 生成夹具，在上述两个验证变量设为 `1` 后执行 `node tests/p0/native-smoke.mjs <夹具exe路径> .p0/p2`。报告 JSON、预览截图、批次截图和合成工作簿保存在受 Git 忽略的 `.p0/p2/`。

## 未完成与风险

| 项目 | 状态与缺失证据 |
| --- | --- |
| 用户业务 Excel 副本逐项对账 | NOT VERIFIED。工作区只找到原 P0 合成 XLS 夹具。待取得脱敏副本后，按实际工作表核对表头、有效行、前导零、日期、重复和导入后档案值，并比较源文件前后哈希。 |
| Windows 7 SP1 x64 实机或虚拟机 | NOT VERIFIED。用户目前没有 Win7 虚拟机。本地测试宿主为 Windows 10。待具备 Win7 SP1 x64 环境后，用微软签名的 WebView2 109 复验冷启动、三种格式、导出下载及撤销。 |
| 来源格式覆盖 | 含密码的工作簿、非 UTF-8 CSV 和其他电子表格格式未验证。既有纸质编号被 Excel 以数字保存时，应用无法还原已丢失的前导零或精度。 |
| 旧设备与极端样本 | NOT VERIFIED。限额和稀疏 XLSX 拒绝有测试。尚无 Win7 低配置设备的峰值内存和长时间运行数据。XLS 读库打开工作簿时会预读各表。 |

本轮止于 P2 本地开发及验收。P3 待用户确认。


## 2026-12-03 补验：从村民档案直接导入名册

村民档案页新增「导入村民名册」。选 XLSX、XLS 或 UTF-8 CSV 后，识别常用表头；识别到姓名后自动生成预览，必要时可手动修正映射，再确认将整批写入本地加密数据库。首个非空行仍为表头。新村民缺档案编号时自动编号；命中已有身份证的保留原档案编号；只有同名或关键身份冲突的行不自动合并。源文件保持原样，家庭成员关系不由姓名推断。

35 个 Rust 单元测试与 2 个格式测试通过。合成 XLSX 覆盖无编号入库、按身份证更新和同名拦截；Windows 10 桌面用合成 CSV 从村民档案页直导，验证自动预览、脱敏、新增 2 条、重复校验及重启后查回。23 个菜单及 P1–P6 回归通过。Win7 目标候选编译及已知 PE 导入检查通过，Win7 实机及真实村民名册仍未复验。验证记录 .p0/resident-import-20261203-100609；候选 SHA-256：66C8AF9948990C22023A14E3361565146745BF8316A0CEB8DD21E5F5BC090E0F。
