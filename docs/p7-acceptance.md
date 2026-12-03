# P7 系统联调验收报告

**结果：Win10 开发机联调通过，发布级验收待完成。** 2026-12-03 从 P6 提交 `13f29a3` 开始，新增联调测试与证据，不改生产逻辑、数据库结构或依赖。测试使用 Win10 Pro 10.0.19045、WebView2 158.0.4370.45、SQLCipher 4.10.0，全部数据为新建合成数据或 P5 已记录的合成库副本。

| 项目 | 实测结果 |
| --- | --- |
| 跨模块功能回归 | PASS。P1–P6 在隔离桌面会话完整跑通，23 条路由在 1280×720 和 1440×900 验证；覆盖人口/家庭历史、表格导入撤销、专项和集体事务、统计和文书、附件、仪表盘及加密备份恢复。冷启动到数据库就绪 960 ms，重开 571 ms。 |
| 数据完整性 | PASS。33 项 Rust 单元测试、2 项格式集成测试通过；原有 001→002 迁移与失败回滚复验通过。万级夹具跨表联查得到 1,000 条、净额 -500 分，原库和恢复后的库结果相同，外键检查为零违规，32 份附件逐件解密后与原件字节一致。 |
| 大数据量 | PASS（本机样本）。10,000 人、5,000 户、10,000 条成员关系、各 1,000 条走访和资金记录、32 份 256 KiB 合成附件。加密备份包 20,936,574 字节；备份约 13.35 秒、恢复并重开约 8.38 秒。SQL 计数及跨表关联查询组合单次为 21 ms／22 ms（恢复前／后），不是界面响应时间或低配机结论。 |
| 旧数据和便携替换 | PASS。校验同一用户下生成的 P5 合成库副本（加密库、DPAPI 文件及七份密文附件），用当前候选打开，搜索旧档案，定位工程附件，分别翻页并检查两页归档 PDF 有渲染内容；保存合成配置后仅移出测试 EXE，数据文件哈希不变，复制 EXE 重装后配置和旧业务可重开，P5 源文件逐个哈希不变。此项不是 MSI/NSIS 测试。 |
| 离线及隐私 | PASS（测试范围内）。桌面测试阻断非本机 HTTP、禁用相关 WebView 后台联网并限制域名解析；监测期间两个会话均未发现非本机 HTTP 请求。临时目录为空；设置更新审计只含时间、模块、动作、状态和标识/结果码，没有记录合成设置值；加密库中未检出该明文。未操作开发机网卡。 |
| 结构与构建来源 | PASS。复用 P6 已验证的 Win7 x64 隔离候选，SHA-256 `47E62727CA7872DB0A01535B58BE7FAEB9D1108311ABBBD180359620C80CE4DB`，未重新发布二进制。ER/字段字典一致性为 63 表、706 列、116 外键、29 种附件归属。 |

实跑证据保存在 Git 忽略的 `.p0/p7-lifecycle-20261203-081833/` 和 `.p0/p7-smoke-20261203-081833/`：前者包含旧数据复开截图、生命周期 JSON 和桌面原始日志，后者包含回归截图与 `native-results.json`。Rust 日志保存在前者。生命周期脚本初次试跑发现测试未主动翻到第 2 页，随后发现 WebView 初始空页被过早刷新；已修正测试步骤及启动等待，最终在新隔离目录完整通过，产品代码未改。

## 本地复验

按 [P0 工具链](p0-verification.md) 配置原生 Perl、外置 Cargo 缓存和 Playwright。保留 [P6 已记录候选](p6-acceptance.md) 和 [P5 合成留样](p5-acceptance.md)；路径可以替换为另一次符合脚本约束的留样。串行执行。

~~~powershell
$env:CARGO_NET_OFFLINE='true'
$env:RUSTC_BOOTSTRAP='1'
$env:CARGO_BUILD_JOBS='2'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CL="$env:CL /D_WIN32_WINNT=0x0601 /DWINVER=0x0601".Trim()
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline -Z build-std --target x86_64-win7-windows-msvc --features p0-fixture,tauri/custom-protocol -- --test-threads=1 --nocapture
$exe='.p0/p6-closeout-20261203-080831/Win7-x64-P6-fixture/village-management.exe'
$sha='47E62727CA7872DB0A01535B58BE7FAEB9D1108311ABBBD180359620C80CE4DB'
node tests/p7/native-lifecycle.mjs $exe $sha '.p0/p5/native-3Uxpon/data' ".p0/p7-lifecycle-$(Get-Date -Format yyyyMMdd-HHmmss)"
$env:VILLAGE_VERIFY_SYSTEM='1'
node tests/p0/native-smoke.mjs $exe ".p0/p7-smoke-$(Get-Date -Format yyyyMMdd-HHmmss)"
python scripts/schema_docs.py --check
~~~

## 未验证与停止点

- **Win7 SP1 x64 实机与实体断网：NOT VERIFIED。** 当前没有可访问的 Win7+WebView2 109；使用 [Win7 实机清单](p6-win7-acceptance.md) 在目标机断网复跑关键路径，不得用开发机 WebView 158 或交叉编译代替。
- **正式安装包的安装、覆盖升级、卸载与重装：NOT VERIFIED。** 本轮验证便携替换及旧数据，不改变系统已安装程序；正式安装器、真实卸载保留数据、实体打印及目标低配负载另验。
- 本轮止于 P7，不启动 P8，不推送、不触发远端 CI。
