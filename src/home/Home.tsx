import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import { Link } from "react-router-dom";
import { errorText } from "../archives/model";
import { moduleGroups } from "../modules";
import { SheetDialog } from "../specialty/RecordPanel";
import "./home.css";

type Notice = { id: string; title: string; due: string | null; kind: string; url: string | null; status: string; automatic: boolean };
type Hit = { title: string; context: string; url: string };
type Totals = {
  residents: number; households: number; assets: string; contracts: number; net: string;
  projects: number; ages: number[]; year: number; trend: [string, string][];
};
type Dashboard = {
  totals: Totals; office: string; animation: boolean; lowPerformance: boolean;
  pinned: [string, string, string][]; notices: Notice[]; more: boolean; cipherVersion:string; schemaVersion:number;
};

const number = new Intl.NumberFormat("zh-CN");
function amount(value: string) {
  const cents = BigInt(value);
  const absolute = cents < BigInt(0) ? -cents : cents;
  const hund = BigInt(100);
  return (cents < BigInt(0) ? "−" : "") + number.format(absolute / hund) + "." + String(absolute % hund).padStart(2, "0");
}

const glyphs = {
  residents:"M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.87M15 3.13a4 4 0 0 1 0 7.75M13 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0",
  households:"M2 11 12 3l10 8M5 10v11h14V10M10 21v-7h4v7",
  assets:"M12 3 2 8l10 5 10-5-10-5Zm-10 9 10 5 10-5M2 16l10 5 10-5",
  projects:"M3 16h18v4H3zm2 0v-3a7 7 0 0 1 4-6m6 0a7 7 0 0 1 4 6v3M10 12V5h4v7",
  documents:"M6 3h8l4 4v14H6zM13 3v5h5m-8 5h4m-4 4h4",
  trend:"M3 3v18h18M6 16l5-6 4 3 6-7m-5 0h5v5",
  spreadsheet:"M4 3h16v18H4zM4 8h16M4 14h16m-10 7V8m4 0v13",
  backup:"M4 7c0-4 16-4 16 0s-16 4-16 0v10c0 4 16 4 16 0V7M4 12c0 4 16 4 16 0",
  print:"M6 10V3h12v7M6 18H3v-8h18v8h-3M6 15h12v6H6z",
  meetings:"M3 5h18v12H7l-4 4zM7 9h10M7 13h7",
  plus:"M12 5v14M5 12h14",
  search:"M16 16l5 5m-3-10a7 7 0 1 1-14 0 7 7 0 0 1 14 0",
  clock:"M12 7v5l3 2m6-2a9 9 0 1 1-18 0 9 9 0 0 1 18 0",
} as const;
type IconName=keyof typeof glyphs;
function Icon({name}:{name:IconName}) {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={glyphs[name]}/></svg>;
}

function StageHud() {
  return <svg className="space-stage-hud" viewBox="0 0 1000 500" preserveAspectRatio="none" aria-hidden="true">
    <g fill="none" stroke="currentColor">
      <path d="M22 65V23h60 M918 23h60v42 M22 435v42h60m836 0h60v-42" opacity=".54"/>
      <path d="M36 97h88l51 26h76 M964 97h-88l-51 26h-76 M36 335h126l71-35h46 M964 335H838l-71-35h-46" opacity=".54"/>
      <path d="M204 158h39l64 28 M796 158h-39l-64 28 M193 264h65l39-19 M807 264h-65l-39-19" opacity=".36" strokeDasharray="3 5"/>
      <path d="M66 459h95m10 0h16m626 0h16m10 0h95" opacity=".29"/>
      <ellipse cx="500" cy="369" rx="326" ry="81" opacity=".32" strokeDasharray="3 9"/>
      <ellipse cx="500" cy="381" rx="366" ry="99" opacity=".20"/>
      <path d="M500 55v30m0 336v16m-12-365h24" opacity=".43"/>
    </g>
    <g fill="currentColor" opacity=".67">
      <circle cx="251" cy="123" r="2"/><circle cx="749" cy="123" r="2"/>
      <circle cx="279" cy="300" r="2"/><circle cx="721" cy="300" r="2"/>
    </g>
  </svg>;
}

function SpaceCapsule({animate,low}:{animate:boolean;low:boolean}) {
  const box=useRef<HTMLDivElement>(null);
  const [mode,setMode]=useState("2d");
  const [prefersLess,setPrefersLess]=useState(()=>matchMedia("(prefers-reduced-motion: reduce)").matches);
  useEffect(()=>{
    const media=matchMedia("(prefers-reduced-motion: reduce)");
    const change=()=>setPrefersLess(media.matches);
    media.addEventListener("change",change);
    return()=>media.removeEventListener("change",change);
  },[]);
  useEffect(()=>{
    if(low||prefersLess){setMode("2d");return;}
    let current=true;
    let dispose:(()=>void)|undefined;
    void import("./scene").then(({mountScene})=>{
      if(!current||!box.current)return;
      dispose=mountScene(box.current,animate,()=>{
        dispose?.();
        dispose=undefined;
        if(current)setMode("2d");
      });
      setMode(animate?"3d":"3d-static");
    }).catch(()=>{if(current)setMode("2d");});
    return()=>{current=false;dispose?.();};
  },[animate,low,prefersLess]);
  return <div className="space-art" data-mode={mode} aria-label="太空舱数据核心">
    <div className="space-horizon" aria-hidden="true"/>
    <div className="space-2d" aria-hidden="true">
      <div className="space-2d-dome">
        <div className="space-2d-hills"/>
        <div className="space-2d-fields"/>
        <div className="space-2d-river"/>
        <div className="space-2d-houses"><i/><i/><i/><i/><i/></div>
      </div>
      <div className="space-2d-rim"/><div className="space-2d-beam"/><div className="space-2d-platform"/>
    </div>
    <div className="space-canvas" ref={box}/>
    <span className="space-scene-state">{mode==="2d"?"二维低动态":mode==="3d-static"?"三维静态":"三维舱体"}</span>
  </div>;
}

export function Search({ dismissOnOpen = false }: { dismissOnOpen?: boolean }) {
  const [value,setValue]=useState("");
  const [hits,setHits]=useState<Hit[]>();
  const [failure,setFailure]=useState("");
  const [busy,setBusy]=useState(false);
  async function search(event:FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if(!value.trim()||busy)return;
    setBusy(true);setHits(undefined);setFailure("");
    try {
      const modules = moduleGroups.flatMap(group => group.entries
        .filter(([, label])=>label.includes(value.trim()))
        .map(([url,title])=>({url,title,context:group.title})));
      const records = await invoke<Hit[]>("system_search",{query:value});
      setHits([...modules,...records]);
    }
    catch(e){setFailure(errorText(e));}
    finally{setBusy(false);}
  }
  return <div className="space-search" onKeyDown={e=>{if(e.key==="Escape"){setHits(undefined);setFailure("");}}}>
    <form onSubmit={e=>void search(e)} role="search">
      <Icon name="search"/><input aria-label="全局搜索" placeholder="搜索姓名、业务名称或编号" maxLength={60}
        autoComplete="off" value={value} onChange={e=>setValue(e.target.value)}/>
      <button type="submit" disabled={busy||!value.trim()}>搜索</button>
    </form>
    {(hits||failure||busy)&&<section className="space-search-results" aria-label="搜索结果">
      <div className="space-search-head"><h2>搜索结果</h2><button type="button" onClick={()=>{setHits(undefined);setFailure("");}}>关闭</button></div>
      {busy&&<p role="status">正在查找本地档案…</p>}
      {failure&&<p role="alert">{failure}</p>}
      {hits?.length?<ul>{hits.map(hit=><li key={hit.url}><Link to={hit.url} onClick={dismissOnOpen ? () => { setHits(undefined); setValue(""); } : undefined}>{hit.title}<small>{hit.context}</small></Link></li>)}</ul>:
        hits&&<p>未匹配到姓名、编号或标题。</p>}
    </section>}
  </div>;
}

function Metric({to,icon,label,value,unit}:{to:string;icon:IconName;label:string;value:string;unit:string}) {
  return <Link className="space-metric" to={to}><Icon name={icon}/>
    <div><span className="space-metric-label">{label}</span><div className="space-metric-value"><strong>{value}</strong><small>{unit}</small></div></div>
  </Link>;
}

const AGE_COLORS=["#44e3e5","#19b9ff","#9274f9","#47688b"];
function Donut({title,labels,values,colors,center,centerLabel}:{title:string;labels:string[];values:number[];colors:string[];center:string;centerLabel:string}) {
  const total=values.reduce((a,b)=>a+b,0);
  let end=0;
  const bands=values.map((n,i)=>{
    const from=end;
    end+=total?n/total*100:0;
    return colors[i]+" "+from+"% "+end+"%";
  });
  const background=total?"conic-gradient("+bands.join(",")+")":"#1c4367";
  return <section className="space-panel space-chart"><h2>{title}</h2><div className="space-donut-grid">
    <div className="space-donut" style={{background}} aria-hidden="true">
      <div><strong>{center}</strong><small>{centerLabel}</small></div>
    </div>
    <ul className="space-chart-legend">{labels.map((label,i)=><li key={label}>
      <i style={{background:colors[i]}} aria-hidden="true"/><span>{label}</span><strong>{number.format(values[i]??0)}</strong>
    </li>)}</ul>
  </div></section>;
}

function Trend({year,trend}:{year:number;trend:[string,string][]}) {
  const series=trend.map(entry=>entry.map(Number));
  const top=Math.max(1,...series.flat());
  const dots=(column:number)=>series.map((row,i)=>[16+(i*320/11),98-(row[column]??0)/top*79]);
  return <section className="space-panel space-chart space-trend">
    <header><h2>{year} 年集体收支</h2><span><i/>收入 <i/>支出</span></header>
    <svg viewBox="0 0 352 103" preserveAspectRatio="none" role="img" aria-label={year+" 年 12 个月集体收入和支出趋势"}>
      <defs><linearGradient id="space-income" x2="0" y2="100%"><stop stopColor="#0d96e8" stopOpacity=".4"/><stop offset="1" stopColor="#0d96e8" stopOpacity=".03"/></linearGradient></defs>
      {[19,45,71,98].map(y=><path key={y} d={"M16 "+y+" H336"} stroke="#356391" strokeDasharray="3 4" opacity=".8"/>)}
      {[0,1].map(column=>{
        const coords=dots(column).map(point=>point.join(",")).join(" ");
        return <g key={column}>{column===0&&<polygon points={"16,98 "+coords+" 336,98"} fill="url(#space-income)"/>}
          <polyline points={coords} fill="none" stroke={column===0?"#3ec9ff":"#b58aff"} strokeWidth="2"/>
          {dots(column).map(([x,y],i)=><circle key={i} cx={x} cy={y} r="3" fill={column===0?"#72dcff":"#c2a0ff"}><title>{i+1}月{column===0?"收入":"支出"} {amount(trend[i][column])} 元</title></circle>)}</g>;
      })}
    </svg>
    <div className="space-trend-axis" aria-hidden="true">
      {["1月","3月","5月","7月","9月","12月"].map((month,i)=><span key={month} style={{gridColumn:[1,3,5,7,9,12][i]}}>{month}</span>)}
    </div>
    <Link to="/statistics">查看统计</Link>
  </section>;
}

function dueText(due:string|null) {
  if(!due)return "未设期限";
  if(due.length===10)return due;
  return new Date(due).toLocaleString("zh-CN",{month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit"});
}
function Reminders({close,updated}:{close:()=>void;updated:()=>void}) {
  const [rows,setRows]=useState<Notice[]>();
  const [status,setStatus]=useState("pending");
  const [page,setPage]=useState(0);
  const [version,refresh]=useState(0);
  const [title,setTitle]=useState("");
  const [due,setDue]=useState("");
  const [busy,setBusy]=useState(false);
  const [failure,setFailure]=useState("");
  useEffect(()=>{
    let current=true;
    setRows(undefined);
    invoke<Notice[]>("system_reminders",{status,page}).then(x=>{if(current)setRows(x);})
      .catch(e=>{if(current)setFailure(errorText(e));});
    return()=>{current=false;};
  },[status,page,version]);
  async function change(action:()=>Promise<unknown>, after?:()=>void) {
    setBusy(true);setFailure("");
    try {await action();after?.();refresh(n=>n+1);updated();}
    catch(e){setFailure(errorText(e));}
    finally{setBusy(false);}
  }
  return <SheetDialog title="待办事项" close={close} className="space-reminders-dialog">
    <form className="special-form-grid" onSubmit={e=>{
      e.preventDefault();void change(()=>invoke("system_reminder_add",{title,due}),()=>{setTitle("");setDue("");setStatus("pending");setPage(0);});
    }}>
      <label>待办标题<input required maxLength={120} value={title} onChange={e=>setTitle(e.target.value)}/></label>
      <label>提醒时间<input type="datetime-local" value={due} onChange={e=>setDue(e.target.value)}/></label>
      <div><button className="archive-primary" disabled={busy||!title.trim()}>添加待办</button></div>
    </form>
    <div className="archive-tools"><label>待办状态<select value={status} onChange={e=>{setStatus(e.target.value);setPage(0);}}>
      <option value="pending">待处理</option><option value="done">已完成</option><option value="dismissed">已忽略</option>
    </select></label></div>
    {failure&&<p className="special-alert" role="alert">{failure}</p>}
    <ul className="space-reminder-list">{rows?.slice(0,25).map(row=><li key={row.id}><div>
      {row.url?<Link to={row.url}>{row.title}</Link>:<strong>{row.title}</strong>}
      <small>{row.automatic?"自动 · ":"手工 · "}{row.kind} · {dueText(row.due)}</small></div>
      {!row.automatic&&row.status==="pending"&&<div className="archive-tools">
        <button type="button" disabled={busy} onClick={()=>void change(()=>invoke("system_reminder_finish",{key:row.id,outcome:"done"}))}>完成</button>
        <button type="button" disabled={busy} onClick={()=>void change(()=>invoke("system_reminder_finish",{key:row.id,outcome:"dismissed"}))}>忽略</button>
      </div>}</li>)}</ul>
    {!rows?.length&&<p role="status">{rows?"暂无这类待办。":"正在读取待办…"}</p>}
    {(page>0||(rows?.length??0)>25)&&<div className="special-pager"><button disabled={page===0} onClick={()=>setPage(page-1)}>上一页</button>
      <span>第 {page+1} 页</span><button disabled={(rows?.length??0)<=25} onClick={()=>setPage(page+1)}>下一页</button></div>}
  </SheetDialog>;
}

const launchers:[IconName,string,string][]=[
  ["residents","村民档案","/residents"],["assets","集体三资","/collective"],["projects","工程项目","/projects"],
  ["meetings","会议公开","/meetings"],["documents","证明文书","/documents"],["trend","查询统计","/statistics"],
];
function Pad({title,icon,children}:{title:string;icon:IconName;children:ReactNode}) {
  return <section className="space-panel"><header className="space-panel-head"><h2><Icon name={icon}/>{title}</h2></header>{children}</section>;
}
export default function Home() {
  const [data,setData]=useState<Dashboard>();
  const [updated,refresh]=useState(0);
  const [notice,setNotice]=useState(false);
  const [error,setError]=useState("");
  const [busy,setBusy]=useState(false);
  useEffect(()=>{
    let current=true;
    invoke<Dashboard>("system_dashboard").then(value=>{if(current)setData(value);})
      .catch(e=>{if(current)setError(errorText(e));});
    return()=>{current=false;};
  },[updated]);
  async function appearance(animation:boolean,lowPerformance:boolean) {
    setBusy(true);setError("");
    try {
      await invoke("system_appearance",{animation,lowPerformance});
      setData(current=>current?{...current,animation,lowPerformance}:current);
    } catch(e){setError(errorText(e));}
    finally{setBusy(false);}
  }
  const totals=data?.totals;
  return <div className="space-home">
    <header className="space-head">
      <div className="space-brand"><h1>首页概览</h1>{data?.office&&<p>{data.office}</p>}</div>
      <Search/>
      <section className="space-storage" aria-label="本地加密存储">
        <p><i aria-hidden="true"/>{data?"数据库已打开":error?"数据库尚未打开":"本地数据库连接中"}</p>
        <dl><dt>加密引擎</dt><dd>{data?"SQLCipher "+data.cipherVersion:"—"}</dd>
          <dt>数据库版本</dt><dd>{data?.schemaVersion??"—"}</dd></dl>
      </section>
    </header>
    {error&&<p className="space-error" role="alert">{error}{!data&&<> <Link to="/backup">打开数据备份与恢复</Link></>}</p>}
    <div className="space-center">
      <div className="space-command">
        <section className="space-stage">
          <StageHud/><div className="space-stage-title"><span aria-hidden="true">VILLAGE DATA CORE</span><h2>村务数据核心舱</h2></div>
          <SpaceCapsule animate={data?.animation??false} low={data?.lowPerformance??true}/>
          <div className="space-metrics space-metrics-left">
            <Metric icon="residents" to="/residents" label="在册人口" value={totals?number.format(totals.residents):"—"} unit="人"/>
            <Metric icon="households" to="/households" label="有效家庭" value={totals?number.format(totals.households):"—"} unit="户"/>
            <Metric icon="assets" to="/collective" label="集体资产原值" value={totals?amount(totals.assets):"—"} unit="元"/>
          </div>
          <div className="space-metrics space-metrics-right">
            <Metric icon="projects" to="/projects" label="工程档案" value={totals?number.format(totals.projects):"—"} unit="项"/>
            <Metric icon="documents" to="/land" label="有效合同" value={totals?number.format(totals.contracts):"—"} unit="份"/>
            <Metric icon="trend" to="/statistics" label="年度收支净额" value={totals?amount(totals.net):"—"} unit="元"/>
          </div>
          <div className="space-motion">
            <button type="button" disabled={!data||busy} aria-pressed={data?.animation??false}
              onClick={()=>void appearance(!data?.animation,data?.lowPerformance??false)}>动画</button>
            <button type="button" disabled={!data||busy} aria-pressed={data?.lowPerformance??false}
              onClick={()=>void appearance(data?.animation??true,!data?.lowPerformance)}>低性能模式</button>
          </div>
        </section>
        <nav className="space-launchers" aria-label="核心业务入口">
          {launchers.map(([icon,label,to])=><Link key={to} to={to}><Icon name={icon}/>{label}</Link>)}
        </nav>
      </div>
      <aside className="space-sidebar">
        <Pad title="待办事项" icon="clock">
          <ul className="space-notices">{data?.notices.map(row=><li key={row.id}><span aria-hidden="true"/>
            {row.url?<Link to={row.url}>{row.title}</Link>:<button type="button" onClick={()=>setNotice(true)}>{row.title}</button>}
            <small>{dueText(row.due)}</small>
          </li>)}</ul>
          {!data?.notices.length&&<p className="space-empty">{data?"暂无待处理事项":"正在读取事项…"}</p>}
          <button type="button" className="space-inline" onClick={()=>setNotice(true)}>{data?.more?"查看全部待办":"管理待办"}</button>
        </Pad>
        <Pad title="快捷操作" icon="plus"><div className="space-shortcuts">
          {data?.pinned.map(([key,label,to])=><Link key={key} to={to}><Icon name={key in glyphs?key as IconName:"documents"}/>{label}</Link>)}
        </div><Link className="space-inline" to="/settings#shortcuts">编辑快捷操作</Link></Pad>
      </aside>
    </div>
    <div className="space-charts">
      <Donut title="人口年龄结构" labels={["0–17 岁","18–59 岁","60 岁及以上","未录生日"]} values={totals?.ages??[0,0,0,0]}
        colors={AGE_COLORS} center={totals?number.format(totals.residents):"—"} centerLabel="在册人口"/>
      <Trend year={totals?.year??new Date().getFullYear()} trend={totals?.trend??Array.from({length:12},()=>["0","0"])}/>
      <section className="space-panel space-chart">
        <h2>村级工程资料</h2>
        <p>按项目名称或金额查询整套资料。</p>
        <Link className="space-inline" to="/projects">查找工程档案</Link>
      </section>
    </div>
    {notice&&<Reminders close={()=>setNotice(false)} updated={()=>refresh(n=>n+1)}/>}
  </div>;
}
