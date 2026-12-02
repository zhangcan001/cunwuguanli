# P0 技术架构审查

## 运行边界

React 19、TypeScript、Vite 和 Tauri 2 承载本地界面。Rust 通过按业务命名的 Commands 接收输入、校验、执行参数化 SQL 和文件操作，并返回最小必要数据。P0 只开放 `storage_status`。应用内无远程 API、遥测、更新器、CDN、远程字体和通用 SQL 或文件系统命令。生产 CSP 限定应用源和 Tauri 内部 IPC。开发服务器仅绑定回环地址。

以本地系统字体和 CSS 变量建立共享组件。首页与业务页保持不同布局，业务导航在壳层共享。Three.js 在首页独立延迟加载，ECharts 随真实统计业务接入。保持主信息层可通过键盘操作和阅读，舱体降级时保留搜索、统计、快捷入口和待办。

## 数据、密钥和附件

- `rusqlite` 使用 `bundled-sqlcipher-vendored-openssl`。Rust 在首次读操作前应用 256 位加密原始密钥，检查 `cipher_version`，尝试读取结构并开启外键。迁移与业务写入都走同一存储层。临时 SQLite 数据留在内存。
- 使用 Windows 随机源生成 32 字节主密钥。通过当前用户范围 DPAPI 以禁止 UI 提示的方式保护主密钥。使用 HKDF-SHA-256 为数据库和附件派生不同子密钥。后续字段加密和精确匹配使用独立目的的密钥。诊断状态不返回密钥、数据库路径或业务数据。
- `%LOCALAPPDATA%\VillageManagement\` 保存本地数据。初始化以工作区锁串行进行。首建将密钥、加密数据库和迁移一起放入暂存目录，成功后整体改名。已有数据库目录中的 DPAPI 文件或数据库缺失、空白、损坏时停止打开并提示，保留现场。数据目录之外的原材料由用户保管。
- P0 附件服务用 AES-256-GCM 和独立 96 位随机 nonce。信封版本及文件 UUID 作为认证附加数据。原件和密文各计算 SHA-256。只写密文，以临时文件原子落盘，读取验证长度、校验和及认证标签。目前单附件上限 32 MiB。业务接入时需处理附件元数据事务、孤儿密文清理、受控预览和跨崩溃清理。
- 数据库所用密钥依赖当前 Windows 用户。恢复在 P6 设计并验证本机备份、附件一致性、便携密码保护、错误备份拒绝和恢复前数据保护。风险涉及丢失用户配置、备份损坏、跨设备失败、密钥轮换及外部预览文件残留。备份时应使用 SQLite Online Backup API 或对整个业务数据集进行受控一致性快照。

本机 DPAPI 依赖及参数参考 [Microsoft CryptProtectData](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)。SQLCipher 的原始密钥和完整性检查参考 [Zetetic SQLCipher API](https://www.zetetic.net/sqlcipher/sqlcipher-api/)。

## 离线文书、表格和图形路线

| 能力 | P0 路线 | 后续接入边界 |
| --- | --- | --- |
| DOCX 模板 | Docxtemplater 基础 MIT 功能 + PizZip 处理本地 DOCX，docx-preview 用浏览器解释并预览 | P5 检查模板变量与缺失值、压缩包大小及结构、外部关系、宏、复杂页眉页脚、长表跨页和不同 Word 版本 |
| PDF | 将同一份渲染后的证明模板按 A4 CSS 打印为 PDF。P0 使用本地 Chromium 输出验证中文和分页 | P5 将受控预览窗口接入 WebView2 `PrintToPdf` 和本地打印预览。原生打印对话框、设备和高保真 Word 布局另验 |
| Excel | Rust Calamine 读取 XLS/XLSX，rust_xlsxwriter 生成 XLSX，Rust csv 兼容 UTF-8 BOM | P2 使用用户文件的副本，校验日期序列、数字格式、编码、公式缓存、列匹配和撤销。标识符以文本保存，CSV 导出制定公式注入防护 |
| Three.js | 本地 WebGL 2 舱体、星点与扫描环探针，限制设备像素比 | P6 用真实界面与统计负载验证普通办公机帧率、显存、休眠和资源释放。支持手动 2D、系统减少动态效果、初始化失败及上下文丢失 |

Native 打印接口见 [Microsoft WebView2 打印文档](https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/print)。

## 复用与来源

工作区盘点确认没有已有业务代码。实施前检索 GitHub 的 Tauri React/TS 初始化、SQLCipher 存储，以及文书、表格和 3D 组件。使用官方工具和库的公共 API。通用窗口配置沿用官方项目结构，根据本机离线、密钥和阶段约束编写最小实现。跳过将普通 SQLite、自动更新或 CI 工作流预装进来的第三方脚手架。

- Tauri 上游 [create-tauri-app](https://github.com/tauri-apps/create-tauri-app) 与 [Tauri](https://github.com/tauri-apps/tauri) 按 MIT／Apache-2.0 发布。项目采用 React + Vite + TypeScript 布局、生成上下文、Commands 和官方 JS API。
- 数据库驱动使用 [rusqlite](https://github.com/rusqlite/rusqlite) 的 MIT 接口和 SQLCipher 构建特性。内置 SQLCipher Community、OpenSSL 和其他传递依赖的归属以Cargo.lock 版本为准，正式发布时整理 notices。
- Rust 加密使用 [RustCrypto AES-GCM](https://github.com/RustCrypto/AEADs) 和 HKDF（MIT／Apache-2.0 双许可）。
- 文书验证使用 [Docxtemplater](https://github.com/open-xml-templating/docxtemplater)、[PizZip](https://github.com/open-xml-templating/pizzip) 和 [docx-preview](https://github.com/volodymyrbaydalka/docxjs) 免费基础功能。
- 表格验证使用 [Calamine](https://github.com/tafia/calamine)、[rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter) 和 [csv](https://github.com/BurntSushi/rust-csv) 的公共接口。Three.js 验证使用 [Three.js](https://github.com/mrdoob/three.js) 的 MIT 实现。
- 生产、Rust 测试和浏览器探针分别由各自的锁文件固定版本。外部基线与验证软件的许可证完整性、依赖安全扫描和分发归属在发布前审查。
