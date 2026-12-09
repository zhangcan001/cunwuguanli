# 商业软件界面改版 · 第三批专项和集体事务

2026-12-09，基于第二批 `d53708b`。第三批覆盖党员管理、妇联工作、计生卫生、土地管理、村务会议及公开。首页、个人证件卡、选民页面、正式数据、数据库结构及已有业务规则均不改。没有新增待归档或进度管理。

- 统一使用已建立的紧凑列表、工具栏、可选列、筛选、摘要及右侧记录详情。借鉴 [SAP Fiori 列表与对象页](https://www.sap.com/design-system/fiori-design-web/v1-145/page-types/floorplans/when-to-use-which-floorplan)、[IBM Carbon 数据表](https://www.carbondesignsystem.com/building-blocks/core/components/data-table/guidelines) 和 [Business Central 的查找和筛选](https://learn.microsoft.com/en-us/dynamics365/business-central/ui-enter-criteria-filters)。
- 党员：个人、所属支部及状态优先。党费并排比较应缴、实缴、缴费状态。活动参与名单从活动或「关联台账」进入。
- 妇联：成员列表优先显示职务和任期结束日；关爱服务先显示服务、对象、日期与状态，办理说明保留在详情。可通过活动详情找参与记录。
- 计生卫生：计生和卫生分栏。卫生列表把下次随访提到前面，不在列表或 XLSX 中暴露必要办理说明。
- 土地：地块名称优先；地块、承包流转和宅基地分栏。合同详情可读所属地块，再回到原合同及原查询，不改变面积、金额或关联关系。
- 会议及公开：会议和公开分开；参会人员由会议详情或「关联台账」进入。新建公开草稿靠前，明确只带来源，不复制会议内容。草稿不打印为公开材料；公开材料可反查来源会议。详情内往返借鉴 [Salesforce Lightning 记录页](https://help.salesforce.com/s/articleView?id=sf.lightning_page_components.htm&language=en_US&type=5)。

## 本机验收

- PASS：`npm.cmd run build`（版本、TypeScript、Vite/Edge 109）；`git diff --check`。Win7 x64 锁定依赖离线构建，独立正常候选未启用 fixture，SHA-256：`36AD6D0DD2EF3B0DDAA4391AFD258ECB098D497B8DDCFF1FB973D7D54C6D2C3B`。
- PASS：Windows 10、WebView2 158，隔离合成库；23 个入口、1280×720/1440×900，未观察到外部页面请求。P0、P1、P2、P3（跳过选民业务）、P4、P11。专项回归覆盖党费和支部往返、妇联导入与撤销、卫生导出脱敏和重点列、土地合同往返并保留筛选、参会、公开草稿为空且不允许公开打印、反查会议及重开。
- PASS：桌面「村务界面改版方案」内 `第三批五页改版实机预览.html`，6 张合成数据实机截图。运行号 `acceptance-143612149`。
- NOT VERIFIED：Win7 SP1 真实装机、正式安装包，以及本轮未修改的综合办公/系统管理完整流程。未安装、未替换现用版本、未执行远端 CI 或推送。

下一批处理综合办公和系统管理剩余页面；首页及选民范围持续保留现状。
