# 商业系统对标改版 · 首批四种页面样板

2026-12-09，基线 `8e48521`。按《商业软件对标与逐页审查》落实第一批。仅前端与验收脚本发生变更；不改首页、现用程序、线上服务、数据库或档号，不新增选民登记、待归档或工程过程管理。

| 页面 | 参考 | 落地 |
| --- | --- | --- |
| 村民档案列表 | [Business Central：快速查找与筛选](https://learn.microsoft.com/en-us/dynamics365/business-central/ui-enter-criteria-filters)、[SAP Fiori：列表布局](https://www.sap.com/design-system/fiori-design-web/v1-145/page-types/floorplans/when-to-use-which-floorplan) | 姓名首列直达档案，搜索和结果工具分开。高级选项折叠，呈现已应用条件；绝不将输入的完整证件号复制到条件标签。退出详情保留已应用条件和页码。团队已明确认可的个人证件卡不重做。 |
| 家庭档案详情 | [SAP Fiori 对象页标题](https://help.sap.com/docs/bas/developing-sap-fiori-app-in-sap-business-application-studio/header)、[Salesforce Lightning 记录页](https://help.salesforce.com/s/articleView?id=sf.customize_records_record_page_view.htm&language=en_US&type=5) | 用简短识别区显示户号、户主、成员数和住址，成员完整占据首屏，变动、时间轴和附件按栏目切换；备注按需展开。 |
| 工程详情和资料 | [SAP Fiori 对象页](https://www.sap.com/design-system/fiori-design-web/v1-145/page-types/floorplans/when-to-use-which-floorplan)、[IBM Carbon 表格](https://www.carbondesignsystem.com/building-blocks/core/components/data-table/guidelines) | 首屏显示项目名、金额和状态。下方直接按原文件名、归档时间和操作查阅整套资料。可多选原件或压缩包，不强制拆分或分类；旧文件仍可查找、导出、作废和恢复。 |
| Excel 导入 | [Salesforce 数据导入向导](https://help.salesforce.com/s/articleView?id=sf.import_with_data_import_wizard.htm&language=en_US&type=5) | 当前阶段独立呈现，后续显示来源摘要。返回修改字段才使旧预览失效；仅浏览映射可直接返回同一预览。提交前要看预览并明确确认；结果进入批次记录，保留原有撤销约束。 |

## 本机复验

- PASS：`npm.cmd run build`（版本检查、TypeScript、Vite/Edge 109 目标）；`git diff --check`。
- PASS：锁定依赖离线使用 `cargo build --locked --offline -Z build-std --target x86_64-win7-windows-msvc` 构建。候选二进制未启用 fixture，仍未启动或安装。SHA-256：`D0D41836C02355CB4CADFA7BF2B7A508DDFE007454EF661AA9A26A23FB88FF50`。
- PASS：Windows 10，WebView2 158.0.4370.61。`node tests/p0/native-smoke.mjs` 启用 Population、Spreadsheet、Collective 与 P11；同时覆盖既有个人档案卡。23 个入口，检查 1280×720/1440×900，无外部请求。实际通过身份精确查询及返回筛选、家庭维护及附件重开、手工表头、预览往返、脱敏、5,000 行取消、批次撤销和重开、工程金额精查、整套原件字节比对、作废/恢复、备份恢复。
- 桌面「村务界面改版方案」下 `首批四页改版实机预览.html` 含四张真实程序合成数据截图。合成回归运行号 `acceptance-125655307`。
- NOT VERIFIED：Win7 SP1 实机、正式安装包，以及本轮未改的其他页面的完整业务验收。未运行远端 CI，未推送。

下一批沿用经过验证的列表、紧凑识别区和分步操作样板再改民政、收缴、三资、治理，不将首页视觉套到业务表格。
