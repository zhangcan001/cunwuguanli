import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { errorText } from "./model";

const filters: Record<string,string> = {
  "":"全部业务",population:"人口变动",civil:"民政",party:"党费与党建",women:"妇联",voters:"选民",
  health:"计生卫生",fees:"收缴",land:"土地与合同",governance:"走访调解",meetings:"会议",office:"综合办公",
};
type Row = {id:string; label:string; category:string; date:string|null; scope:string; archived:boolean;
  href:string|null; dueCents:number|null; paidCents:number|null; attachments:number;};
type Timeline = {rows:Row[]; more:boolean; dueCents:number; paidCents:number};
const yuan=(cents:number)=>(cents/100).toFixed(2)+" 元";

export function DossierTimeline({kind, id}: {kind:"residents"|"households"; id:string}) {
  const [category,setCategory]=useState("");
  const [page,setPage]=useState(0);
  const [data,setData]=useState<Timeline>();
  const [error,setError]=useState("");
  useEffect(()=>{
    let active=true;
    setError(""); setData(undefined);
    invoke<Timeline>("archive_timeline",{kind,id,category,page})
      .then(result=>{if(active)setData(result);})
      .catch(e=>{if(active)setError(errorText(e));});
    return ()=>{active=false;};
  },[kind,id,category,page]);

  return <section className="panel archive-panel" aria-label="综合业务时间轴">
    <h2>{kind==="households"?"一户一档：综合业务时间轴":"一人一档：综合业务时间轴"}</h2>
    <p>{kind==="households"?"按业务发生日核对成员关系，不把迁出后业务归到原家庭。合计仅含家庭直接收缴。":"根据个人档案关联业务，所列金额为原记录金额。"} </p>
    <div className="archive-tools">
      <details><summary>从档案办理业务</summary><div className="archive-tools">
        {[
          ["/civil-affairs","civil_affairs_cases","民政登记"],
          ["/women","women_service_records","妇联服务"],
          ["/family-health","family_service_records","计生服务"],
          ["/collections","collection_records","收缴记录"],
          ["/governance","visit_records","走访记录"],
          ...(kind==="residents"?[["/party","party_profiles","党员档案"],["/family-health","health_service_records","卫生服务"]]:[]),
        ].map(([path,table,label])=><Link key={table} to={path+"?table="+table+"&newFrom="+kind+"&subject="+id}>{label}</Link>)}
      </div></details>
      <label>业务类型筛选<select value={category} onChange={event=>{setCategory(event.target.value); setPage(0);}}>
        {Object.entries(filters).map(([code,label]) => <option value={code} key={code}>{label}</option>)}
      </select></label>
    </div>
    {error && <p role="alert">{error}</p>}
    {!error && !data && <p role="status">正在核对关联业务…</p>}
    {data && <>
      <p>有效直接收缴：应缴 {yuan(data.dueCents)}，实缴 {yuan(data.paidCents)}，差额 {yuan(data.dueCents-data.paidCents)}。</p>
      {data.rows.length===0 ? <p>没有符合条件的业务。</p> :
      <div className="archive-table"><table aria-label="业务时间轴">
        <thead><tr><th>业务日期</th><th>类别</th><th>原始记录</th><th>归属与记录状态</th><th>金额 / 资料</th></tr></thead>
        <tbody>{data.rows.map(row=><tr key={row.id}>
          <td>{row.date?.slice(0,10)||"无明确业务日期"}</td><td>{filters[row.category]||row.category}</td>
          <td>{row.href?<Link to={row.href}>{row.label}</Link>:row.label}</td>
          <td>{row.scope}{row.archived?" · 已归档":""}</td>
          <td>{row.dueCents!==null?"应缴 "+yuan(row.dueCents)+" · 实缴 "+yuan(row.paidCents??0):""}
              {row.attachments>0?" · "+row.attachments+" 个附件":""}</td>
        </tr>)}</tbody>
      </table></div>}
      {(page>0||data.more)&&<div className="archive-tools">
        <button type="button" disabled={page===0} onClick={()=>setPage(p=>p-1)}>上一页业务</button>
        <span>第 {page+1} 页</span><button type="button" disabled={!data.more} onClick={()=>setPage(p=>p+1)}>下一页业务</button>
      </div>}
    </>}
  </section>;
}
