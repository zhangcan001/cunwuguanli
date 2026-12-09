import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Feedback, OfficePage, OfficeSurface, Pager, useAction } from "../office/OfficeComponents";
import { saveLocalCopy } from "../localFiles";
import { date } from "./model";

const labels:Record<string,string>={
  system:"系统",backup:"备份恢复",dashboard:"首页待办",spreadsheet:"Excel 导入导出",population:"人口档案",
  residents:"村民档案",households:"家庭档案",print:"打印中心",documents:"证明及文书",ledgers:"自定义台账",
  civil:"民政对象","civil-affairs":"民政对象",party:"党员管理",women:"妇联工作",voters:"选民管理",
  "family-health":"计生卫生",collections:"收缴管理",archive_file:"添加附件",change_membership:"变更家庭关系",
  land:"土地管理",collective:"集体三资",governance:"村务治理",projects:"村级工程项目",meetings:"会议及公开",
  startup:"启动",configure:"保存设置",configure_view:"调整首页显示",configure_schedule:"调整备份计划",
  create_reminder:"添加待办",close_reminder:"处理待办",export_history:"导出操作历史",
  backup_failed:"备份失败",backup_interrupted:"备份中断",invalid_backup:"完整性检查失败",restore_rejected:"恢复验证失败",emergency_recovery:"主库不可读时从备份恢复",
  create:"新增",update:"修改",archive:"归档",void_attachment:"作废附件",import:"导入",export:"导出",undo:"撤销",verify:"验证备份",restore:"恢复",
  request:"发起打印",save_template:"保存模板",failure:"失败",success:"成功",cancelled:"已取消",
  manual:"手动",automatic:"自动",before_restore:"恢复前保护",retention_io:"清理受限",
};
type Entry={id:string;date:string;module:string;action:string;outcome:string;code:string|null};
const empty={module:"",action:"",outcome:"",start:"",end:""};
export default function History(){
  const [options,setOptions]=useState<[string[],string[]]>([[],[]]);
  const [rows,setRows]=useState<Entry[]>();
  const [fields,setFields]=useState(empty);
  const [filter,setFilter]=useState(empty);
  const [page,setPage]=useState(0);
  const [refetch,refresh]=useState(0);
  const action=useAction();
  useEffect(()=>{
    let current=true;
    invoke<[string[],string[]]>("system_history_options").then(x=>{if(current)setOptions(x);})
      .catch(()=>{if(current)action.setError("无法读取操作筛选选项。");});
    return()=>{current=false;};
  },[refetch]);
  useEffect(()=>{
    let current=true;
    setRows(undefined);
    invoke<Entry[]>("system_history",{filter,page}).then(x=>{if(current)setRows(x);})
      .catch(()=>{if(current){setRows([]);action.setError("无法查询操作历史，请检查日期范围。");}});
    return()=>{current=false;};
  },[filter,page,refetch]);
  const scope=[filter.module,filter.action,filter.outcome].filter(Boolean).map(key=>labels[key]??key);
  if(filter.start||filter.end)scope.push((filter.start||"不限起日")+" 至 "+(filter.end||"不限止日"));
  return <OfficePage section="系统管理" title="操作历史" text="查看本机的操作和反馈，不展示档案正文或附件内容。">
    <OfficeSurface title="审计记录" summary={scope.length?"已应用："+scope.join(" · "):"显示全部范围，最新操作在前。"}
      actions={<button type="button" disabled={!rows?.length||action.busy} onClick={()=>void action.run(async()=>{
      const bytes=await invoke<string>("system_history_export",{filter});
      saveLocalCopy("操作历史.xlsx",bytes,"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
      refresh(n=>n+1);
      },"已发起下载。")}>导出筛选结果</button>}>
      <form className="archive-tools office-filter" onSubmit={e=>{e.preventDefault();action.setError("");setFilter({...fields});setPage(0);}}>
        <label>起始日期<input type="date" value={fields.start} onChange={e=>setFields({...fields,start:e.target.value})}/></label>
        <label>结束日期<input type="date" value={fields.end} onChange={e=>setFields({...fields,end:e.target.value})}/></label>
        {(["module","action","outcome"] as const).map((field,i)=><label key={field}>{["模块","操作","结果"][i]}<select
          aria-label={["模块","操作","结果"][i]} value={fields[field]} onChange={e=>setFields({...fields,[field]:e.target.value})}>
          <option value="">全部</option>{(options[i]??["success","failure","cancelled"]).map(option=><option key={option} value={option}>{labels[option]??option}</option>)}
        </select></label>)}
        <button className="archive-primary">查询</button>
        <button type="button" onClick={()=>{action.setError("");setFields(empty);setFilter({...empty});setPage(0);}}>重置</button>
      </form>
      <Feedback error={action.error} message={action.message}/>
      <div className="archive-table"><table aria-label="操作历史"><thead><tr><th>时间</th><th>模块</th><th>操作</th><th>结果</th><th>结果说明</th></tr></thead>
        <tbody>{rows?.slice(0,25).map(row=><tr key={row.id}><td className="desk-date">{date(row.date)}</td><td>{labels[row.module]??row.module}</td>
          <td>{labels[row.action]??row.action}</td><td><span className={"system-status "+row.outcome}>{labels[row.outcome]??row.outcome}</span></td>
          <td>{row.code?(labels[row.code]??row.code):"—"}</td></tr>)}
        {!rows?.length&&<tr><td colSpan={5}>{rows?"暂无匹配的操作记录。":"正在查询操作历史…"}</td></tr>}</tbody>
      </table></div>
      <Pager page={page} more={(rows?.length??0)>25} onChange={setPage}/>
    </OfficeSurface>
  </OfficePage>;
}
