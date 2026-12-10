import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Feedback, OfficePage, OfficeSurface, Pager, useAction } from "../office/OfficeComponents";
import { SheetDialog } from "../specialty/RecordPanel";
import { date, fileSize } from "./model";
import type { Status } from "./model";

type Entry = { id:string; name:string; mode:string; protection:string; status:string; started:string; size:number|null; verified:string|null; result:string|null };
type Details = { schema:number; created:number; databaseBytes:number; attachments:number; protection:string; emergency:boolean };
type Outcome = { id:string; verified:Details; retentionWarning:boolean };
type RestoreApply = { status:"busy" } | { status:"restored"; details:Details };
type DialogMode = { type:"portable"|"verify"|"restore"; entry?:Entry };

const modeText:Record<string,string>={manual:"手动",automatic:"自动",before_restore:"恢复前保护"};
const protectionText:Record<string,string>={device:"本机用户",portable_password:"便携密码"};
const statusText:Record<string,string>={verified:"已校验",failed:"失败",pending:"未完成",removed:"已按保留规则清理"};
type Availability = "normal" | "emergency" | "unavailable";
type BackupAvailability = { mode:Availability; backupDirectory:string|null; message?:string|null };

function BackupDialog({dialog,change,close,emergency}:{dialog:DialogMode;change:()=>void;close:()=>void;emergency:boolean}){
  const [password,setPassword]=useState("");
  const [again,setAgain]=useState("");
  const [confirmed,setConfirmed]=useState(false);
  const [result,setResult]=useState<Details>();
  const [prepared,setPrepared]=useState<{ticket:string;details:Details}>();
  const action=useAction();
  const {type,entry}=dialog;
  const portable=type==="portable";
  const restore=type==="restore";
  const needsPassword=portable||!entry||entry.protection==="portable_password";
  const title=portable?"创建便携备份":restore?"恢复数据":"完整性校验";
  async function submit() {
    await action.run(async()=>{
      if(portable){
        if(password!==again)throw "两次输入的密码不一致。";
        const output=await invoke<Outcome>("system_backup_now",{password});
        setResult(output.verified);change();
        if(output.retentionWarning)action.setError("备份已保存，旧版本清理未完成。");
      }else if(restore){
        const preview=await invoke<{ticket:string;details:Details}|null>("system_backup_restore_preview",{
          key:entry?.id??null,password:needsPassword?password:null,
        });
        if(preview)setPrepared(preview);
        return;
      }else{
        const details=await invoke<Details|null>("system_backup_file",{
          key:entry?.id??null,password:needsPassword?password:null,apply:false,confirmed:false,
        }).catch(error=>{
          change();
          throw error;
        });
        if(!details)return;
        setResult(details);
        if(!restore)change();
      }
      setPassword("");setAgain("");
    });
  }
  function release(ticket:string) {
    void invoke("system_backup_restore_release",{ticket}).catch(()=>undefined);
  }
  function dismiss() {
    if(action.busy || (restore && result))return;
    if(prepared)release(prepared.ticket);
    close();
  }
  function clearPreview() {
    setPrepared(undefined);setConfirmed(false);setPassword("");
    change();
  }
  async function apply() {
    if(!prepared || !confirmed)return;
    await action.run(async()=>{
      const ticket=prepared.ticket;
      let outcome:RestoreApply;
      try{
        outcome=await invoke<RestoreApply>("system_backup_restore_apply",{ticket,password:needsPassword?password:null,confirmed:true});
      }catch(error){
        release(ticket);
        clearPreview();
        throw error;
      }
      if(outcome.status==="busy")throw "正在处理另一项备份或恢复，请完成后重试。";
      clearPreview();
      setResult(outcome.details);
    });
  }
  return <SheetDialog title={title} close={dismiss} className="system-backup-dialog">
    {entry&&<p className="special-muted">{modeText[entry.mode]} · {date(entry.started)} · {protectionText[entry.protection]}</p>}
    {result?<div>
      <p className="special-notice" role="status">{restore
        ? result.emergency ? "恢复已验证，原数据目录已保留。" : "恢复已验证，现有数据保护备份已写入。"
        : portable ? "便携备份已生成并校验。" : "备份完整性检查通过。"}</p>
      <dl className="system-detail"><dt>备份时间</dt><dd>{date(new Date(result.created*1000).toISOString())}</dd>
        <dt>数据库版本</dt><dd>{result.schema}</dd><dt>数据库大小</dt><dd>{fileSize(result.databaseBytes)}</dd>
        <dt>加密附件</dt><dd>{result.attachments} 个</dd><dt>保护方式</dt><dd>{protectionText[result.protection]}</dd></dl>
      {restore&&<div className="archive-tools"><button className="archive-primary" disabled={action.busy}
        onClick={()=>void action.run(()=>invoke("system_restart"))}>重启并启用恢复数据</button></div>}
    </div>:prepared?<div>
      <p className="special-notice" role="status">备份已校验，尚未恢复。请核对以下信息。</p>
      <dl className="system-detail">
        <dt>备份时间</dt><dd>{date(new Date(prepared.details.created*1000).toISOString())}</dd>
        <dt>数据库版本</dt><dd>{prepared.details.schema}</dd>
        <dt>加密附件</dt><dd>{prepared.details.attachments} 个</dd>
        <dt>保护方式</dt><dd>{protectionText[prepared.details.protection]}</dd>
      </dl>
      <label className="system-check"><input type="checkbox" checked={confirmed}
        disabled={action.busy} onChange={e=>setConfirmed(e.target.checked)}/>{emergency
        ? "确认使用这份备份恢复，并保留原数据目录"
        : "确认使用这份备份恢复，并保留当前数据的保护备份"}</label>
      <div className="archive-tools"><button type="button" disabled={action.busy} onClick={dismiss}>取消</button>
        <button type="button" className="archive-primary" disabled={action.busy||!confirmed}
          onClick={()=>void apply()}>确认恢复</button></div>
    </div>:<form onSubmit={e=>{e.preventDefault();void submit();}}>
      {portable&&<p>便携备份用于更换电脑或 Windows 用户。请妥善保管密码，遗失后无法解锁。</p>}
      {restore&&<p className="special-alert">{emergency
        ? "当前数据库无法打开。应用会保留原数据目录，验证备份后在重启时启用恢复的数据。"
        : "恢复会让应用在重启后使用备份中的数据。继续前，应用会校验备份并另行保护当前数据。"}</p>}
      <fieldset className="special-form-grid" disabled={action.busy}>
        {needsPassword&&<label>{portable||entry?"备份密码":"便携备份密码（本机备份留空）"}<input type="password"
          autoComplete={portable?"new-password":"current-password"} minLength={portable?12:undefined} maxLength={256}
          required={portable||!!entry} value={password} onChange={e=>setPassword(e.target.value)}/></label>}
        {portable&&<label>确认密码<input type="password" autoComplete="new-password" minLength={12} maxLength={256}
          required value={again} onChange={e=>setAgain(e.target.value)}/></label>}
      </fieldset>
      <div className="archive-tools"><button className="archive-primary" disabled={action.busy}>
        {action.busy?"正在处理…":portable?"创建并校验":entry?"开始校验":"选择文件并校验"}
      </button></div>
    </form>}
    <Feedback error={action.error}/>
  </SheetDialog>;
}

export default function Backup(){
  const [access,setAccess]=useState<BackupAvailability>();
  const availability=access?.mode;
  const [status,setStatus]=useState<Status>();
  const [automatic,setAutomatic]=useState(true);
  const [time,setTime]=useState("02:00");
  const [retention,setRetention]=useState(30);
  const [backupWarning,setBackupWarning]=useState(false);
  const [items,setItems]=useState<Entry[]>();
  const [latest,setLatest]=useState<Entry>();
  const [dialog,setDialog]=useState<DialogMode>();
  const [page,setPage]=useState(0);
  const [revision,update]=useState(0);
  const action=useAction();

  useEffect(()=>{
    let current=true;
    invoke<BackupAvailability>("system_backup_availability").then(value=>{if(current)setAccess(value);})
      .catch(()=>{if(current)setAccess({mode:"unavailable",backupDirectory:null});});
    return()=>{current=false;};
  },[]);
  useEffect(()=>{
    if(availability!=="normal")return;
    let current=true;
    invoke<Status>("system_settings").then(result=>{
      if(!current)return;
      setStatus(result);setAutomatic(result.settings.automatic);
      setTime(result.settings.backupTime);setRetention(result.settings.retention);
    }).catch(()=>{if(current)action.setError("无法读取本机备份计划。");});
    return()=>{current=false;};
  },[availability]);
  useEffect(()=>{
    if(availability!=="normal")return;
    let current=true;
    const load=()=>{
      void invoke<Entry[]>("system_backups",{page}).then(rows=>{
        if(!current)return;
        setItems(rows);
        if(page===0)setLatest(rows.find(row=>row.status==="verified"));
      })
        .catch(()=>{if(current)action.setError("无法读取备份历史。");});
      if(page>0)void invoke<Entry[]>("system_backups",{page:0}).then(rows=>{
        if(current)setLatest(rows.find(row=>row.status==="verified"));
      }).catch(()=>{});
      void invoke<boolean>("system_backup_warning").then(warning=>{if(current)setBackupWarning(warning);})
        .catch(()=>{});
    };
    setItems(undefined);load();
    const timer=window.setInterval(load,10000);
    return()=>{current=false;window.clearInterval(timer);};
  },[page,revision,availability]);

  const refresh=()=>{setPage(0);update(n=>n+1);};

  if(availability!=="normal")return <OfficePage section="系统管理" title="数据备份与恢复">
    {availability==="emergency"?<>
      <p className="special-alert" role="alert">{access?.message??"当前数据库无法打开。可以选择已保存的加密备份进行校验或恢复。"}</p>
      {access?.backupDirectory&&<section className="archive-panel panel system-panel">
        <h2>本机备份目录</h2><p className="system-path">{access.backupDirectory}</p>
      </section>}
      <div className="archive-tools">
        <button onClick={()=>setDialog({type:"verify"})}>校验文件</button>
        <button className="archive-primary" onClick={()=>setDialog({type:"restore"})}>恢复备份文件</button>
      </div>
      {dialog&&<BackupDialog dialog={dialog} change={refresh} close={()=>setDialog(undefined)} emergency/>}
    </>:<p role="status">{availability==="unavailable"?(access?.message??"无法锁定数据目录。请关闭其他实例或检查目录权限。"):"正在检查本地数据…"}</p>}
  </OfficePage>;
  return <OfficePage section="系统管理" title="数据备份与恢复" text="将加密数据库、附件和必要配置一起保存在本机。"
    actions={<><button className="archive-primary" disabled={action.busy} onClick={()=>void action.run(async()=>{
      try{
        const made=await invoke<Outcome>("system_backup_now",{password:null});
        action.setMessage(made.retentionWarning?"备份已完成。旧版本清理未完成。":"本机备份已生成并校验。");
      }finally{refresh();}
    })}>立即备份</button><button disabled={action.busy} onClick={()=>setDialog({type:"portable"})}>创建便携备份</button></>}>
    <Feedback error={action.error} message={action.message}/>
    {backupWarning&&<p className="special-alert" role="alert">上次自动备份未完成。软件运行时会重试；请检查磁盘空间、目录权限及附件，或手动立即备份。</p>}
    {action.busy&&<p role="status">正在处理本机文件，请稍候…</p>}
    <OfficeSurface title="备份状态" className="office-backup-status">
      <dl className="office-backup-facts">
        <div><dt>最近已校验</dt><dd>{date(latest?.verified??null)}</dd></div>
        <div><dt>保护方式</dt><dd>{latest?protectionText[latest.protection]:"—"}</dd></div>
        <div><dt>备份大小</dt><dd>{fileSize(latest?.size??null)}</dd></div>
      </dl>
      <details className="office-disclosure"><summary>查看本机备份目录</summary>
        <p className="system-path">{status?.backupDirectory??"—"}</p>
      </details>
      <details className="office-disclosure" data-backup-plan><summary>每日备份计划</summary>
        <form className="special-form-grid" onSubmit={e=>{e.preventDefault();void action.run(
          ()=>invoke("system_backup_schedule",{automatic,time,retention}),"备份计划已保存。");}}>
          <label className="system-check special-full"><input type="checkbox" checked={automatic}
            onChange={e=>setAutomatic(e.target.checked)}/>启用每日自动备份</label>
          <label>本地备份时间<input type="time" required value={time} onChange={e=>setTime(e.target.value)}/></label>
          <label>保留最近版本数<input type="number" min="1" max="365" required value={retention}
            onChange={e=>setRetention(Number(e.target.value))}/></label>
          <div className="special-full"><p className="special-muted">应用运行时按计划检查，到点后启动应用也可补做当日备份。</p>
            <button disabled={action.busy||!status}>保存备份计划</button></div>
        </form>
      </details>
    </OfficeSurface>
    <section className="office-recovery" aria-label="恢复工具">
      <div><h2>恢复工具</h2><p>校验不会替换数据。恢复需单独确认，并在重启后生效。</p></div>
      <div className="workbench-actions">
        <button type="button" disabled={action.busy} onClick={()=>setDialog({type:"verify"})}>校验文件</button>
        <button type="button" className="office-restore" disabled={action.busy} onClick={()=>setDialog({type:"restore"})}>恢复备份文件</button>
      </div>
    </section>
    <OfficeSurface title="备份历史">
      <div className="archive-table"><table aria-label="备份历史">
        <thead><tr>{["备份时间","类型","保护","大小","状态","操作"].map(cell=><th key={cell}>{cell}</th>)}</tr></thead>
        <tbody>{items?.slice(0,25).map(entry=><tr key={entry.id}><td className="desk-date">{date(entry.started)}</td>
          <td>{modeText[entry.mode]}</td><td>{protectionText[entry.protection]}</td><td>{fileSize(entry.size)}</td>
          <td><span className={"system-status "+entry.status}>{entry.result==="invalid_backup"?"备份损坏或缺失":entry.result==="backup_interrupted"?"上次备份中断":statusText[entry.status]}</span></td>
          <td className="office-table-actions">{entry.status==="verified"&&<>
            <button type="button" disabled={action.busy} onClick={()=>setDialog({type:"verify",entry})}>校验</button>
            <button type="button" disabled={action.busy} onClick={()=>setDialog({type:"restore",entry})}>恢复</button>
            <button type="button" disabled={action.busy} onClick={()=>void action.run(async()=>{
              try {
                if(await invoke<boolean>("system_backup_export",{key:entry.id}))action.setMessage("备份副本已保存到所选位置。");
              }finally{refresh();}
            })}>保存副本</button></>}</td>
        </tr>)}
        {!items?.length&&<tr><td colSpan={6}>{items?"暂无备份。":"正在读取备份历史…"}</td></tr>}
        </tbody></table></div>
      <Pager page={page} more={(items?.length??0)>25} onChange={setPage}/>
    </OfficeSurface>
    {dialog&&<BackupDialog dialog={dialog} change={refresh} close={()=>setDialog(undefined)} emergency={false}/>}
  </OfficePage>;
}
