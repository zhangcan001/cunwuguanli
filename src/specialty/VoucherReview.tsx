import { invoke } from "@tauri-apps/api/core";
import { useState, type Ref } from "react";
import { Link } from "react-router-dom";
import { errorText } from "../archives/model";
import { saveLocalCopy } from "../localFiles";

const initial={from:"",to:"",category:"",voucher:""};
type Line={id:string;category:string;summary:string;amount:string;attachments:number};
type Group={
  date:string;direction:string;number:string;total:string;duplicate:boolean;
  faceAmount:string|null;entryTotal:string|null;balance:"matched"|"mismatch"|"missing"|"none";lines:Line[];
};
const balanceText:Record<Group["balance"],string>={
  matched:"票面相符",
  mismatch:"票面与凭证分录合计不符",
  missing:"尚未登记票面金额",
  none:"无凭证号，不能登记票面",
};

export function VoucherReview({ onBack, heading }: { onBack: () => void; heading: Ref<HTMLHeadingElement> }){
  const [values,setValues]=useState(initial);
  const [applied,setApplied]=useState<typeof initial>();
  const [groups,setGroups]=useState<Group[]>();
  const [faces,setFaces]=useState<Record<string,string>>({});
  const [error,setError]=useState("");
  const [page,setPage]=useState(0);
  const [busy,setBusy]=useState(false);
  function groupKey(group:Pick<Group,"date"|"direction"|"number">){
    return group.date+"|"+group.direction+"|"+group.number;
  }
  async function run(action:()=>Promise<void>){
    setError("");setBusy(true);
    try {await action();}catch(e){setError(errorText(e));}finally{setBusy(false);}
  }
  function load(result:Group[]){
    setGroups(result);
    setFaces(Object.fromEntries(result.filter(group=>group.number).map(group=>[
      groupKey(group), group.faceAmount ?? "",
    ])));
  }
  return <section className="panel archive-panel desk-vouchers" aria-labelledby="desk-voucher-title">
      <header className="desk-voucher-heading">
        <div><h2 id="desk-voucher-title" ref={heading} tabIndex={-1}>三资凭证明细核对</h2>
          <p>按日期、收支方向及凭证号归组。分录小计只汇总选定范围里的明细；票面金额单独登记，用于与该凭证全部有效分录的合计（凭证分录合计）核对。</p></div>
        <button type="button" onClick={onBack}>返回资金收支</button>
      </header>
      <form className="archive-tools" onSubmit={event=>{event.preventDefault();void run(async()=>{
        const result=await invoke<Group[]>("specialty_voucher_reconcile",{filter:values});
        setPage(0);setApplied({...values});load(result);
      });}}>
        {Object.entries({from:"对账起日",to:"对账止日",category:"精确类别",voucher:"精确凭证号"}).map(([field,label])=>{
          const key=field as keyof typeof initial;
          return <label key={field}>{label}<input type={key==="from"||key==="to"?"date":"text"} value={values[key]}
            disabled={busy} onChange={event=>setValues(prev=>({...prev,[key]:event.target.value}))}/></label>;
        })}
        <button className="archive-primary" disabled={busy}>核对明细</button>
        <button type="button" disabled={busy||!applied||!groups?.length} onClick={()=>void run(async()=>{
          const data=await invoke<string>("specialty_voucher_export",{filter:applied});
          saveLocalCopy("三资凭证明细核对.xlsx",data,"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
        })}>导出核对明细 XLSX</button>
      </form>
      {error&&<p role="alert">{error}</p>}
      {groups === undefined && !error && <p className="desk-voucher-hint">设置日期或凭证号，再点击「核对明细」。</p>}
      {groups?.length===0&&<p className="desk-voucher-hint" role="status">未找到符合条件的有效明细。</p>}
      {!!groups?.length && <p className="desk-voucher-hint" role="status">共 {groups.length} 组凭证。展开一组可查看原记录并登记票面金额。</p>}
      {groups?.slice(page*20,(page+1)*20).map(group=>{
        const key=groupKey(group);
        return <details className="desk-voucher-group" key={group.lines[0].id}>
          <summary>{group.date} · {group.direction==="income"?"收入":"支出"} · {group.number||"无凭证号"}：{group.lines.length} 笔，分录小计 {group.total} 元
            {group.entryTotal && group.entryTotal!==group.total ? " · 凭证分录合计 "+group.entryTotal+" 元" : ""}
            {group.faceAmount ? " · 票面 "+group.faceAmount+" 元" : ""}
            {" · "+balanceText[group.balance]}
            {group.duplicate?" · 有相同明细待核对":""}</summary>
          {group.number && <div className="archive-tools desk-voucher-face">
            <label>票面金额（元）<input inputMode="decimal" disabled={busy} value={faces[key] ?? ""}
              onChange={event=>setFaces(prev=>({...prev,[key]:event.target.value}))}/></label>
            <button type="button" className="archive-primary" disabled={busy || !(faces[key] ?? "").trim()}
              onClick={()=>void run(async()=>{
                await invoke("specialty_voucher_save",{input:{
                  number:group.number,date:group.date,direction:group.direction,
                  faceAmount:(faces[key] ?? "").trim(),
                }});
                if(!applied)return;
                load(await invoke<Group[]>("specialty_voucher_reconcile",{filter:applied}));
              })}>保存票面金额</button>
            <span role="status">{balanceText[group.balance]}</span>
          </div>}
          <ul className="archive-history">{group.lines.map(line=><li key={line.id}>
            <Link to={"/collective?table=collective_fund_records&record="+line.id}>{line.category} · {line.summary}</Link> · {line.amount} 元
            {line.attachments>0?" · "+line.attachments+" 个附件":""}
          </li>)}</ul>
        </details>;
      })}
      {!!groups&&groups.length>20&&<div className="archive-tools">
        <button type="button" disabled={page===0} onClick={()=>setPage(n=>n-1)}>上一组凭证</button>
        <button type="button" disabled={(page+1)*20>=groups.length} onClick={()=>setPage(n=>n+1)}>下一组凭证</button>
      </div>}
  </section>;
}
