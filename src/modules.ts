export const moduleGroups = [
  { title: "工作中心", entries: [["/", "首页概览"]] },
  { title: "人口档案", entries: [["/residents", "村民档案"], ["/households", "家庭档案"]] },
  { title: "专项业务", entries: [
    ["/civil-affairs", "民政对象"], ["/party", "党员管理"], ["/women", "妇联工作"],
    ["/voters", "选民管理"], ["/family-health", "计生卫生"], ["/collections", "收缴管理"],
  ] },
  { title: "集体事务", entries: [
    ["/land", "土地管理"], ["/collective", "集体三资"], ["/governance", "村务治理"],
    ["/projects", "村级工程项目"], ["/meetings", "村务会议及公开"],
  ] },
  { title: "综合办公", entries: [
    ["/statistics", "查询统计"], ["/spreadsheet", "Excel 导入导出"], ["/archives", "档案资料中心"],
    ["/documents", "证明及文书"], ["/ledgers", "自定义台账"], ["/print", "打印中心"],
  ] },
  { title: "系统管理", entries: [
    ["/backup", "数据备份与恢复"], ["/settings", "系统设置"], ["/history", "操作历史"],
  ] },
] as const;
