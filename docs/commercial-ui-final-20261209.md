# 商业对标界面改版 · 综合办公及系统管理收尾

2026-12-09，基于 `ae5d737`，完成 8 个剩余页面，累计改版 21 个业务入口。现有导航共 23 个入口；首页与选民页面保留原样。无 Rust、数据库迁移、安装配置或正式数据变更。未发布、未推送，不触发远端 CI。

| 页面 | 改动 |
| --- | --- |
| 查询统计 | 条件与结果分区，下载和打印放在结果旁；分布按需展开，分组回查能收起并返回结果。 |
| 档案资料中心 | 首列强调文件，分类与关键词可重置；来源、预览和下载仍独立。 |
| 证明及文书 | 模板和生成件归档分栏，上传只在模板库；保留 Word/PDF 预览、下载、加密归档和打印。 |
| 自定义台账 | 先选版本再查记录，统计、导出和打印在结果操作区；历史模板仍仅供查阅既有记录。 |
| 打印中心 | 打印请求历史优先，业务快捷入口按需展开；明确请求系统打印不等于实际出纸。 |
| 数据备份与恢复 | 日常备份与恢复区分，计划可展开；从旧页浏览不影响最新有效备份摘要；校验、确认、保留当前数据、重启仍按原流程。 |
| 系统设置 | 机构、首页、打印、安全、数据字典分栏；跨栏保留待保存设置；首页快捷入口可直达首页显示。 |
| 操作历史 | 显示已应用的范围，一键重置；导出仍是已应用的条件。 |

继续借鉴 [SAP Fiori 的列表与详情布局](https://www.sap.com/design-system/fiori-design-web/v1-145/page-types/floorplans/when-to-use-which-floorplan)、[Business Central 查找筛选](https://learn.microsoft.com/en-us/dynamics365/business-central/ui-enter-criteria-filters)、[IBM Carbon 数据表及工具区](https://www.carbondesignsystem.com/building-blocks/core/components/data-table/guidelines)，不将首页视觉套到表格。

## 复验

- PASS：版本一致性、TypeScript、Vite Edge 109 构建；`git diff --check`。锁定依赖离线构建 Win7 x64 fixture 与普通候选；普通候选未启动，SHA-256 `0C2F382C376E747A7C5B1DD5FB0904DC02E6C490F37064773AED2BEBAC8DBBE5`。
- PASS：Windows 10 / WebView2 158，隔离合成库，23 入口、1280×720/1440×900、无外部 WebView 请求。P0–P6（P3 跳过选民业务）及 P9/P11 场景，涵盖明细回查、PDF/Word、打印请求模拟、台账旧版和附件来源、台账 720px 首屏、跨栏设置、自动和手动备份、错误密码/篡改拒绝、恢复保护及重开。
- PASS：桌面「村务界面改版方案」的 `全套业务页面改版实机总览.html`，汇集 21 张分批采集的 Windows 合成实机截图。本轮运行号 `acceptance-170748677`。
- NOT VERIFIED：Windows 7 SP1 实机、正式安装包、实体打印。现用软件和正式数据未动。
