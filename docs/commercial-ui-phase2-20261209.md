# 商业软件界面改版 · 第二批专项工作台

2026-12-09，基于首批样板 `ef7b8d6`。本批民政对象、收缴管理、集体三资、村务治理。首页、现用程序、数据、原筛选语义以及数据保护和金额计算均未改。不新增选民业务、待归档或工程过程管理。

- 借鉴 [SAP Fiori 列表与对象页](https://www.sap.com/design-system/fiori-design-web/v1-145/page-types/floorplans/when-to-use-which-floorplan) 和 [Business Central 的查找、筛选](https://learn.microsoft.com/en-us/dynamics365/business-central/ui-enter-criteria-filters)：列表用紧凑栏目和表格工具区，次要列可展开；没有条件时不显示空筛选条；统计只呈现当前查询范围，不再重复共计条数。批量导入可直接访问，导出及类别管理在「更多操作」。
- 民政：对象主表首屏显示类别、认定状态和到期日，进入复核或帮扶后可返回来源对象。
- 收缴：项目和缴费分栏；欠缴入口明确显示「只看欠缴」与项目关联，查询范围内应缴、实缴、欠缴同排。
- 三资：期间、类别及方向查询保留。凭证明细有独立工作区，支持回原记录、导出、返回原表和原筛选。合计沿用原始精度，不把明细小计当凭证票面金额。表格依照 [IBM Carbon 表格工具区](https://www.carbondesignsystem.com/building-blocks/core/components/data-table/guidelines) 尽量把操作放在需要它的列表旁。
- 治理：首层为事件、走访、调解；事件历史、调解参与人、过程与回访及责任区域在「关联台账」。记录抽屉的关联业务移至靠前位置，子列表可返回来源记录及原筛选。[Salesforce Lightning 记录页](https://help.salesforce.com/s/articleView?id=sf.lightning_page_components.htm&language=en_US&type=5)

## 验收

- PASS：`npm.cmd run build`（版本、TypeScript、Vite/Edge 109）；`git diff --check`。
- PASS：锁定依赖离线构建 Win7 x64 fixture 和正常候选（正常候选未启用 fixture）；SHA-256：`37B88363CC3D7629DB9162129754D71ECB76FDE44F2D02873EE76A13EF1BDFB2`。
- PASS：Windows 10 / WebView2 158.0.4370.61 合成库。`VILLAGE_VERIFY_DESK_BATCH=1`，同时启用 P1/P2/P4/P11。23 个入口、1280×720/1440×900、无外部页面请求。通过民政录入、附件和复核往返，欠缴 100.00 的查询与收据，净额 -20.02 的期间类别查询、凭证核对导出并回原账，治理事件历史与调解回访，并跑过首批居民、家庭、工程和 Excel 路径。合成运行号 `acceptance-130328563`。
- PASS：桌面「村务界面改版方案」的 `第二批四页改版实机对照.html` （10 张合成数据实机截图、导航、420px 和离线展开）。
- NOT VERIFIED：Windows 7 SP1 实机及正式安装包；未运行其他未改模块的专项套件（本轮未录入选民合成业务）。未发布、未推送、未替换现用程序。
