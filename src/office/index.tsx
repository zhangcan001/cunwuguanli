
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { saveLocalCopy } from "../localFiles";
import {
  Feedback, FilePreview, OfficePage, OfficeSurface, PAGE, Pager, PaperPreview, useAction,
} from "./OfficeComponents";
import type { FileData, Printable } from "./OfficeComponents";
import { simpleWord, wordMime, workbookMime } from "./files";
import { DocumentsPage } from "./Documents";
import { LedgerPage } from "./Ledger";

type Report={key:string;label:string;dates:boolean;groups:[string,string][];value:string|null};
type Scope={report:string;group:string;from:string;to:string};
type Data={title:string;heading:string;measure:string|null;total:number;rows:{label:string;count:number;value:string|null}[]};
const initialScope:Scope={report:"residents",group:"status",from:"",to:""};

function StatisticsPage(){
  const [reports,setReports]=useState<Report[]>([]);
  const [form,setForm]=useState(initialScope);
  const [filter,setFilter]=useState(initialScope);
  const [data,setData]=useState<Data>();
  const [drill,setDrill]=useState<{label:string;page:number;rows:{id:string;url:string;date:string|null;value:string|null}[];more:boolean}>();
  const drillTitle=useRef<HTMLHeadingElement>(null);
  const [print,setPrint]=useState<Printable>();
  const [pdf,setPdf]=useState<string>();
  const action=useAction();
  const report=reports.find(item=>item.key===form.report);
  useEffect(()=>{
    let active=true;
    invoke<Report[]>("office_reports").then(rows=>{if(active)setReports(rows);})
      .catch(()=>{if(active)action.setError("无法读取统计范围。");});
    return()=>{active=false;};
  },[]);
  useEffect(()=>{
    let active=true;
    setData(undefined);setDrill(undefined);
    invoke<Data>("office_statistics",{filter}).then(next=>{if(active)setData(next);})
      .catch(e=>{if(active)action.setError(typeof e==="string"?e:"无法读取统计。");});
    return()=>{active=false;};
  },[filter]);

  useEffect(()=>{ if (drill) drillTitle.current?.focus(); },[drill]);

  async function drillDown(label:string,page:number){
    await action.run(async()=>{
      const rows=await invoke<{rows:{id:string;url:string;date:string|null;value:string|null}[];more:boolean}>(
        "office_statistics_records",{filter,label,page});
      setDrill({label,page,...rows});
    });
  }

  function paper():Printable|undefined{
    if(!data)return;
    const columns=[data.heading,"记录数",...(data.measure?[data.measure]:[])];
    const rows=data.rows.map(row=>[row.label,String(row.count),...(data.measure?[row.value??""]:[])]);
    const note=(filter.from||filter.to?(filter.from||"不限起日")+" 至 "+(filter.to||"不限截止"):"全部有效记录")+"，共 "+data.total+" 条。";
    return {title:data.title+"统计",columns,rows,note};
  }
  return <OfficePage title="查询统计" text="按业务范围、分组和适用期间汇总有效记录。">
    <Feedback error={action.error} message={action.message}/>
    <OfficeSurface title="统计条件">
      <form className="archive-tools office-filter" onSubmit={e=>{e.preventDefault();action.setError("");setFilter({...form});}}>
        <label>统计范围<select value={form.report} onChange={e=>{
          const next=reports.find(item=>item.key===e.target.value);
          if(next)setForm({report:next.key,group:next.groups[0][0],from:next.dates?form.from:"",to:next.dates?form.to:""});
        }}>{reports.map(item=><option key={item.key} value={item.key}>{item.label}</option>)}</select></label>
        <label>分组维度<select value={form.group} onChange={e=>setForm({...form,group:e.target.value})}>
          {report?.groups.map(([key,label])=><option key={key} value={key}>{label}</option>)}</select></label>
        {report?.dates&&<>
          <label>统计开始日期<input type="date" value={form.from} onChange={e=>setForm({...form,from:e.target.value})}/></label>
          <label>统计截止日期<input type="date" value={form.to} onChange={e=>setForm({...form,to:e.target.value})}/></label>
        </>}
        <button className="archive-primary">查询</button>
      </form>
    </OfficeSurface>
    {!data&&!action.error&&<p className="office-loading" role="status">正在计算统计结果…</p>}
    {data&&<OfficeSurface title={data.title+"统计"} summary={paper()?.note}
      actions={<><button type="button" disabled={action.busy} onClick={()=>void action.run(async()=>saveLocalCopy(
          data!.title+".xlsx",await invoke<string>("office_statistics_export",{filter}),workbookMime),"已生成导出文件。")}>导出 XLSX</button>
        <button type="button" disabled={!data} onClick={()=>{
          const doc=paper();if(doc)saveLocalCopy(doc.title+".docx",simpleWord(doc.title,doc.note?[doc.note]:[],doc.columns,doc.rows),wordMime);
        }}>下载 Word</button>
        <button type="button" onClick={()=>{setPdf(undefined);setPrint(paper());}}>预览及打印</button></>}>
      {!!data.rows.length&&<details className="office-disclosure"><summary>查看分组分布</summary>
        <div className="office-chart" aria-label="按记录数分布">
        {data.rows.slice(0,8).map(row=><div key={row.label}>
          <div className="office-bar-label"><span>{row.label}</span><strong>{row.count}</strong></div>
          <div className="special-track" aria-hidden="true"><div style={{width:100*row.count/Math.max(1,data.total)+"%"}}/></div>
        </div>)}
      </div></details>}
      <p className="office-table-hint">点击分组名称，可回查构成统计的原始记录。</p>
      <div className="archive-table">
        <table aria-label="统计结果" id="office-statistics-result" tabIndex={-1}><thead><tr><th scope="col">{data.heading}</th><th scope="col">记录数</th>
          {data.measure&&<th scope="col">{data.measure}</th>}</tr></thead><tbody>
          {!data.rows.length&&<tr><td colSpan={3}>当前范围暂无记录。</td></tr>}
          {data.rows.map(row=><tr key={row.label}><td><button type="button" disabled={action.busy} onClick={()=>void drillDown(row.label,0)}>{row.label}</button></td><td>{row.count}</td>
            {data.measure&&<td>{row.value??"—"}</td>}</tr>)}</tbody></table>
      </div>
    </OfficeSurface>}
    {drill&&<section className="panel archive-panel" aria-label="统计原始记录">
      <div className="office-surface-head"><h2 ref={drillTitle} tabIndex={-1}>{drill.label} · 原始记录</h2>
        <button type="button" onClick={()=>{setDrill(undefined);document.getElementById("office-statistics-result")?.focus();}}>收起明细</button></div>
      <p>统计期间：{filter.from||"不限起日"} 至 {filter.to||"不限止日"}；仅有效记录。</p>
      <ul className="archive-history">{drill.rows.map((row,index)=><li key={row.id}><Link to={row.url}>原始记录 {drill.page*30+index+1}</Link>
        {row.date?" · "+row.date:""}{row.value!==null?" · "+row.value:""}</li>)}</ul>
      <div className="archive-tools">
        <button type="button" disabled={drill.page===0||action.busy} onClick={()=>void drillDown(drill.label,drill.page-1)}>上一页明细</button>
        <button type="button" disabled={!drill.more||action.busy} onClick={()=>void drillDown(drill.label,drill.page+1)}>下一页明细</button>
      </div>
    </section>}
    {print&&<PaperPreview paper={print} title={print.title} source="report" close={()=>setPrint(undefined)}
      pdfReady={pdf} onPdf={setPdf}/>}
  </OfficePage>;
}

type Item={id:string;name:string;mime:string;bytes:number;date:string;kind:string;entity:string;owner:string;source:string;url:string|null};
const archiveKinds:Record<string,string>={"":"全部资料",business:"业务附件",template:"文书模板",document:"文书生成件",ledger:"台账附件"};

function ArchivesPage(){
  const [kind,setKind]=useState("");
  const [query,setQuery]=useState("");
  const [search,setSearch]=useState("");
  const [page,setPage]=useState(0);
  const [rows,setRows]=useState<Item[]>();
  const [file,setFile]=useState<FileData>();
  const action=useAction();
  useEffect(()=>{
    let active=true;
    setRows(undefined);
    invoke<Item[]>("office_archive_list",{kind,query:search,offset:page*PAGE})
      .then(items=>{if(active)setRows(items);}).catch(()=>{if(active)action.setError("无法读取档案资料。");});
    return()=>{active=false;};
  },[kind,search,page]);
  function read(item:Item,preview:boolean){
    void action.run(async()=>{
      const file=await invoke<FileData>("office_archive_read",{key:item.id});
      if(preview)setFile(file);else saveLocalCopy(file.name,file.data,file.mime);
    });
  }
  return <OfficePage title="档案资料中心" text="检索本机业务附件、文书和台账资料，并打开关联记录。">
    <Feedback error={action.error}/>
    <OfficeSurface title="本机资料" summary="点击归属查看原业务；预览和下载不会改变原文件。">
      <form className="archive-tools office-filter" onSubmit={e=>{e.preventDefault();setSearch(query);setPage(0);}}>
        <label>资料分类<select value={kind} onChange={e=>{setKind(e.target.value);setPage(0);}}>
          {Object.entries(archiveKinds).map(([key,label])=><option key={key} value={key}>{label}</option>)}</select></label>
        <label className="office-search">文件名或归属<input maxLength={100} value={query} autoComplete="off"
          placeholder="输入文件名或归属关键词" onChange={e=>setQuery(e.target.value)}/></label>
        <button className="archive-primary">查询</button>
        <button type="button" onClick={()=>{setKind("");setQuery("");setSearch("");setPage(0);}}>重置</button>
      </form>
      <div className="archive-table"><table aria-label="档案资料"><thead><tr>
        {["文件","类别","归属","大小","入库时间","操作"].map(col=><th key={col} scope="col">{col}</th>)}</tr></thead>
        <tbody>
          {!rows?.length&&<tr><td colSpan={6}>{rows?"未找到匹配资料。":"正在读取…"}</td></tr>}
          {rows?.map(item=><tr key={item.id+item.owner}><td className="office-key">{item.name}</td><td>{archiveKinds[item.kind]}</td>
            <td>{item.url?<Link to={item.url}>{item.source||"关联记录"}</Link>:item.source||"—"}</td>
            <td className="office-number">{Math.ceil(item.bytes/1024)} KiB</td><td className="desk-date">{new Date(item.date).toLocaleString("zh-CN")}</td>
            <td className="office-table-actions"><button type="button" disabled={action.busy} onClick={()=>read(item,true)}>预览</button>
              <button type="button" disabled={action.busy} onClick={()=>read(item,false)}>下载</button></td></tr>)}
        </tbody></table></div>
      <Pager page={page} more={rows?.length===PAGE} onChange={setPage}/>
    </OfficeSurface>
    {file&&<FilePreview file={file} close={()=>setFile(undefined)}/>}
  </OfficePage>;
}

type Job={id:string;title:string;source:string;status:string;requestedAt:string;paper:string|null};

function PrintCenter(){
  const [rows,setRows]=useState<Job[]>();
  const [page,setPage]=useState(0);
  const [revision,update]=useState(0);
  const action=useAction();
  const labels:Record<string,string>={document:"文书",report:"统计报表",ledger:"台账",meeting:"会议",voters:"选民名单",receipt:"收据",public:"公开资料"};
  const statuses:Record<string,string>={queued:"待交给系统",submitted:"已请求系统打印",failed:"请求失败",cancelled:"已取消"};
  useEffect(()=>{
    let active=true;
    invoke<Job[]>("office_print_jobs",{offset:page*PAGE}).then(items=>{if(active)setRows(items);})
      .catch(()=>{if(active)action.setError("无法读取打印任务。");});
    return()=>{active=false;};
  },[page,revision]);
  return <OfficePage title="打印中心" text="从业务材料的预览发起系统打印，查看本机请求历史。"
    actions={<button type="button" onClick={()=>update(n=>n+1)}>刷新</button>}>
    <Feedback error={action.error}/>
    <OfficeSurface title="打印请求" summary="“已请求系统打印”不代表纸张已实际输出，设备和份数在 Windows 打印窗口中确认。">
      <div className="archive-table"><table aria-label="打印请求"><thead><tr>
        {["材料","来源","预览纸张","请求时间","状态"].map(col=><th key={col} scope="col">{col}</th>)}</tr></thead><tbody>
        {!rows?.length&&<tr><td colSpan={5}>{rows?"暂无打印请求。":"正在读取…"}</td></tr>}
        {rows?.map(row=><tr key={row.id}><td>{row.title}</td><td>{labels[row.source]??row.source}</td>
          <td>{row.paper||"—"}</td><td className="desk-date">{new Date(row.requestedAt).toLocaleString("zh-CN")}</td>
          <td><span className="workbench-status" data-status={row.status==="submitted"?"active":row.status}>{statuses[row.status]??row.status}</span></td></tr>)}</tbody></table></div>
      <Pager page={page} more={rows?.length===PAGE} onChange={setPage}/>
    </OfficeSurface>
    <details className="office-shortcuts"><summary>从业务页面打开打印预览</summary>
      <div className="office-print-nav">
        <Link to="/documents">文书归档</Link><Link to="/statistics">查询统计</Link><Link to="/ledgers">自定义台账</Link>
        <Link to="/voters">选民名单</Link><Link to="/collections">缴费收据</Link><Link to="/meetings">会议资料</Link>
      </div>
    </details>
  </OfficePage>;
}

export default function OfficeRoute({ route }: { route: string }) {
  switch(route){
    case "/statistics":return <StatisticsPage/>;
    case "/archives":return <ArchivesPage/>;
    case "/documents":return <DocumentsPage/>;
    case "/ledgers":return <LedgerPage/>;
    case "/print":return <PrintCenter/>;
    default:return null;
  }
}
