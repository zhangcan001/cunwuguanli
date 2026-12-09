
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { SheetDialog } from "../specialty/RecordPanel";
import { encodeFile, saveLocalCopy } from "../localFiles";
import {
  Feedback, FilePreview, OfficePage, OfficeSurface, PAGE, Pager, PaperPreview, SubjectPicker, noSubject, useAction,
} from "./OfficeComponents";
import type { FileData, Printable, Selected } from "./OfficeComponents";
import { workbookMime } from "./files";

const kinds = {
  text:"短文本",long_text:"长文本",integer:"整数",decimal:"小数",money:"金额",date:"日期",
  single:"单选",multi:"多选",boolean:"是或否",attachment:"附件",
};
type Kind=keyof typeof kinds;
type Field={key:string;label:string;kind:Kind;required:boolean;options:string[]};
type Template={id:string;code:string;name:string;description:string;revision:number;status:string;fields:Field[]};
type Row={id:string;number:string;date:string;kind:string;owner:string;subject:string;remarks:string;revision:string;
  archived:boolean;values:Record<string,string>;names:Record<string,string>};
type Filter={template:string;query:string;from:string;to:string;archived:boolean;record:string|null};
type Listing={rows:Row[];total:number};
type Stats={count:number;items:[string,string][]};
const emptyField:Field={key:"",label:"",kind:"text",required:false,options:[]};
const initialScope={query:"",from:"",to:"",archived:false};

function multi(value:string|undefined): string[] {
  try {return JSON.parse(value||"[]") as string[];}catch{return [];}
}
function display(row:Row,field:Field){
  const value=row.values[field.key]??"";
  if(field.kind==="attachment")return row.names[field.key]??"";
  if(field.kind==="boolean")return value==="1"?"是":value==="0"?"否":"";
  if(field.kind==="multi")return multi(value).join("、");
  return value;
}

function TemplateEditor({ basedOn,close,save }: {basedOn?:Template;close:()=>void;save:(key:string)=>void}) {
  const [code,setCode]=useState(basedOn?.code??"");
  const [name,setName]=useState(basedOn?.name??"");
  const [description,setDescription]=useState(basedOn?.description??"");
  const [rows,setRows]=useState((basedOn?.fields??[emptyField]).map(field=>({
    ...field,ident:crypto.randomUUID(),lines:field.options.join("\n"),
  })));
  const action=useAction();

  function submit(e:FormEvent){
    e.preventDefault();
    void action.run(async()=>{
      const fields=rows.map(({key,label,kind,required,lines})=>({
        key,label,kind,required,options:["single","multi"].includes(kind)?lines.split(/\r?\n/).map(v=>v.trim()).filter(Boolean):[],
      }));
      save(await invoke<string>("office_ledger_template_save",{input:{code,name,description,fields}}));
    });
  }
  return <SheetDialog title={basedOn?"建立台账新版本":"新建台账模板"}
    close={()=>{if(!action.busy)close();}} className="special-drawer">
    <Feedback error={action.error}/>
    <p className="special-muted">模板字段按版本保存，旧记录继续使用原版本。</p>
    <form onSubmit={submit}><fieldset disabled={action.busy}>
      <div className="special-form-grid">
        <label>模板代码<input required readOnly={!!basedOn} maxLength={40} value={code} onChange={e=>setCode(e.target.value)}/></label>
        <label>模板名称<input required maxLength={110} value={name} onChange={e=>setName(e.target.value)}/></label>
        <label className="special-wide">模板说明<textarea maxLength={300} value={description} onChange={e=>setDescription(e.target.value)}/></label>
      </div>
      {rows.map((row,index)=>{
        function update(next:Partial<typeof row>){setRows(prev=>prev.map(item=>item.ident===row.ident?{...item,...next}:item));}
        return <fieldset className="office-fieldset" key={row.ident}>
          <legend>字段 {index+1}</legend>
          <div className="special-form-grid">
            <label>字段代码<input required value={row.key} maxLength={40} onChange={e=>update({key:e.target.value})}/></label>
            <label>字段名称<input required value={row.label} maxLength={70} onChange={e=>update({label:e.target.value})}/></label>
            <label>字段类型<select value={row.kind} onChange={e=>update({kind:e.target.value as Kind})}>
              {Object.entries(kinds).map(([v,label])=><option key={v} value={v}>{label}</option>)}</select></label>
            <label className="archive-check"><input type="checkbox" checked={row.required}
              onChange={e=>update({required:e.target.checked})}/>必填字段</label>
            {["single","multi"].includes(row.kind)&&<label className="special-wide">选项（每行一个）
              <textarea required value={row.lines} maxLength={3050} onChange={e=>update({lines:e.target.value})}/></label>}
          </div>
          <div className="special-dialog-actions"><button type="button" disabled={rows.length===1}
            onClick={()=>setRows(prev=>prev.filter(item=>item.ident!==row.ident))}>移除字段</button></div>
        </fieldset>;
      })}
      <div className="special-dialog-actions">
        <button type="button" disabled={rows.length>=40} onClick={()=>setRows(prev=>[...prev,{...emptyField,ident:crypto.randomUUID(),lines:""}])}>添加字段</button>
        <button className="archive-primary" disabled={action.busy}>保存台账模板</button>
      </div>
    </fieldset></form>
  </SheetDialog>;
}

function RecordEditor({ template,row,close,save }: {template:Template;row?:Row;close:()=>void;save:()=>void}) {
  const [number,setNumber]=useState(row?.number??"");
  const [date,setDate]=useState(row?.date??"");
  const [subject,setSubject]=useState<Selected>(row?{kind:row.kind,id:row.owner,name:row.subject}:noSubject);
  const [remarks,setRemarks]=useState(row?.remarks??"");
  const [values,setValues]=useState<Record<string,string>>(row?.values??{});
  const [files,setFiles]=useState<Record<string,File>>({});
  const action=useAction();

  function submit(e:FormEvent){
    e.preventDefault();
    void action.run(async()=>{
      const attached:Record<string,{name:string;data:string}>={};
      for(const [key,file] of Object.entries(files)){
        if(file.size>8*1024*1024)throw "台账单个附件不得超过 8 MiB。";
        attached[key]={name:file.name,data:await encodeFile(file)};
      }
      await invoke("office_ledger_record_save",{input:{template:template.id,record:row?[row.id,row.revision]:null,
        number,date,kind:subject.kind,subject:subject.id,remarks,values,files:attached}});
      save();
    });
  }
  return <SheetDialog title={row?"编辑台账记录":"新增台账记录"}
    close={()=>{if(!action.busy)close();}} className="special-drawer">
    <Feedback error={action.error}/>
    <form onSubmit={submit}><fieldset disabled={action.busy}>
      <div className="special-form-grid">
        <label>记录编号<input required maxLength={80} value={number} onChange={e=>setNumber(e.target.value)}/></label>
        <label>业务日期<input type="date" value={date} onChange={e=>setDate(e.target.value)}/></label>
      </div>
      <SubjectPicker value={subject} change={setSubject}/>
      <div className="special-form-grid">
        {template.fields.map(field=>{
          const v=values[field.key]??"";
          const change=(value:string)=>setValues(prev=>({...prev,[field.key]:value}));
          if(field.kind==="multi")return <fieldset key={field.key}><legend>{field.label}{field.required&&" *"}</legend>
            {field.options.map(option=><label key={option} className="archive-check office-checkbox">
              <input type="checkbox" checked={multi(v).includes(option)} onChange={e=>change(JSON.stringify(
                e.target.checked?[...multi(v),option]:multi(v).filter(item=>item!==option)))}/>{option}</label>)}</fieldset>;
          if(field.kind==="attachment")return <fieldset key={field.key}>
            <legend>{field.label}{field.required&&" *"}</legend>
            <label>选择{field.label}<input type="file" onChange={e=>{
              const selected=e.target.files?.[0];e.target.value="";
              if(selected)setFiles(prev=>({...prev,[field.key]:selected}));
            }}/></label>
            {files[field.key]||v ? <p>{files[field.key]?.name??row?.names[field.key]} <button type="button" onClick={()=>{
              setFiles(prev=>{const next={...prev};delete next[field.key];return next;});change("");
            }}>移除</button></p>:null}</fieldset>;
          const label=field.label+(field.required?" *":"");
          return <label key={field.key} className={field.kind==="long_text"?"special-wide":undefined}>{label}
            {field.kind==="single"||field.kind==="boolean"?<select required={field.required} value={v} onChange={e=>change(e.target.value)}>
              <option value="">请选择</option>{(field.kind==="boolean"?[["1","是"],["0","否"]]:field.options.map(k=>[k,k]))
                .map(([key,title])=><option key={key} value={key}>{title}</option>)}</select>:
              field.kind==="long_text"?<textarea required={field.required} rows={3} maxLength={3000} value={v} onChange={e=>change(e.target.value)}/>:
                <input required={field.required} type={field.kind==="date"?"date":"text"} maxLength={240}
                  inputMode={["integer","money","decimal"].includes(field.kind)?"decimal":undefined}
                  value={v} onChange={e=>change(e.target.value)}/>}</label>;
        })}
        <label className="special-wide">记录备注<textarea value={remarks} onChange={e=>setRemarks(e.target.value)} maxLength={1500}/></label>
      </div>
      <div className="special-dialog-actions"><button className="archive-primary" disabled={action.busy}>保存记录</button></div>
    </fieldset></form>
  </SheetDialog>;
}

export function LedgerPage(){
  const [params,setParams]=useSearchParams();
  const linked=params.get("record");
  const [templates,setTemplates]=useState<Template[]>([]);
  const [key,setKey]=useState("");
  const [templatePage,setTemplatePage]=useState(0);
  const template=templates.find(item=>item.id===key);
  const [scope,setScope]=useState(initialScope);
  const [applied,setApplied]=useState(initialScope);
  const [data,setData]=useState<Listing>();
  const [stats,setStats]=useState<Stats>();
  const [page,setPage]=useState(0);
  const [rev,bump]=useState(0);
  const [design,setDesign]=useState<"new"|"version">();
  const [editing,setEditing]=useState<Row|null>();
  const [selected,setSelected]=useState<Row>();
  const [archiving,setArchiving]=useState(false);
  const [file,setFile]=useState<FileData>();
  const [print,setPrint]=useState<Printable>();
  const [pdf,setPdf]=useState<string>();
  const action=useAction();
  const filter:Filter={template:key,...applied,record:linked};

  useEffect(()=>{
    let active=true;
    invoke<Template[]>("office_ledger_templates",{offset:templatePage*PAGE,record:linked}).then(rows=>{
      if(!active)return;
      setTemplates(rows);setKey(prev=>rows.some(row=>row.id===prev)?prev:rows[0]?.id??"");
    }).catch(()=>{if(active)action.setError("无法读取台账模板。");});
    return()=>{active=false;};
  },[templatePage,rev,linked]);

  useEffect(()=>{
    if(!key)return;
    let active=true;
    setData(undefined);setStats(undefined);
    invoke<Listing>("office_ledger_records",{filter,offset:page*PAGE}).then(rows=>{
      if(active)setData(rows);
    }).catch(()=>{if(active)action.setError("无法读取台账记录。");});
    return()=>{active=false;};
  },[key,applied,page,rev,linked]);

  function reset(){
    setParams({});setScope(initialScope);setApplied(initialScope);setPage(0);
  }

  return <OfficePage title="自定义台账" text="配置可复用的字段模板，按版本填报和查询。"
    actions={<><button type="button" onClick={()=>setDesign("new")}>新建台账模板</button>
      {template&&<button type="button" onClick={()=>setDesign("version")}>建立新版本</button>}
      {template?.status==="active"&&<button className="archive-primary" type="button" onClick={()=>setEditing(null)}>新增记录</button>}</>}>
    <Feedback error={action.error} message={action.message}/>
    <OfficeSurface title="选择台账版本" className="office-ledger-picker"
      summary="历史版本可以查阅，新增只写入有效版本。"
      actions={<>
        <select aria-label="台账版本" value={key} onChange={e=>{setKey(e.target.value);reset();}}>
          {!templates.length&&<option value="">暂无模板</option>}
          {templates.map(row=><option key={row.id} value={row.id}>{row.name} v{row.revision}{row.status==="active"?"":"（历史）"}</option>)}</select>
        {!linked&&<Pager page={templatePage} more={templates.length===PAGE} onChange={next=>{setTemplatePage(next);setPage(0);}}/>}
        {linked&&<button type="button" onClick={reset}>查看全部记录</button>}
      </>}>{null}</OfficeSurface>
    {template&&<OfficeSurface title={template.name+" v"+template.revision}
      summary={data ? "共 "+data.total+" 条 · "+(applied.archived?"已归档记录":"有效记录") : "正在读取记录…"}
      actions={<>
        <button type="button" disabled={action.busy||!data} onClick={()=>void action.run(async()=>setStats(
          await invoke<Stats>("office_ledger_statistics",{filter})))}>统计当前筛选</button>
        <button type="button" disabled={action.busy||!data} onClick={()=>void action.run(async()=>saveLocalCopy(
          template.name+".xlsx",await invoke<string>("office_ledger_export",{filter}),workbookMime),"已生成导出文件。")}>导出 XLSX</button>
        <button type="button" disabled={!data?.rows.length} onClick={()=>{
          setPdf(undefined);
          setPrint({title:template.name,columns:["记录编号","业务日期","关联档案",...template.fields.slice(0,4).map(f=>f.label)],
            rows:(data?.rows??[]).map(row=>[row.number,row.date,row.subject,...template.fields.slice(0,4).map(f=>display(row,f))]),
            note:"第 "+(page+1)+" 页，共 "+(data?.total??0)+" 条。"});
        }}>打印本页</button>
      </>}>
      <form className="archive-tools office-filter" onSubmit={e=>{e.preventDefault();setApplied({...scope});setPage(0);}}>
        <label>记录查询<input value={scope.query} maxLength={100} onChange={e=>setScope({...scope,query:e.target.value})}/></label>
        <label>日期起<input type="date" value={scope.from} onChange={e=>setScope({...scope,from:e.target.value})}/></label>
        <label>日期止<input type="date" value={scope.to} onChange={e=>setScope({...scope,to:e.target.value})}/></label>
        <label className="archive-check"><input type="checkbox" checked={scope.archived}
          onChange={e=>setScope({...scope,archived:e.target.checked})}/>已归档</label>
        <button className="archive-primary">查询</button>
        <button type="button" onClick={reset}>重置</button>
      </form>
      {stats&&<section className="office-box" aria-label="台账统计"><h3>共 {stats.count} 条</h3>
        <div className="office-summary">{stats.items.map(([label,value])=><div key={label}><span>{label}</span><strong>{value}</strong></div>)}</div></section>}
      <div className="archive-table">
        <table aria-label="台账记录"><thead><tr>{["记录编号","业务日期","关联档案",...template.fields.slice(0,5).map(f=>f.label),
          "操作"].map((col,i)=><th key={i} scope="col">{col}</th>)}</tr></thead><tbody>
          {!data?.rows.length&&<tr><td colSpan={4+Math.min(5,template.fields.length)}>{data?"暂无符合条件的记录。":"正在读取…"}</td></tr>}
          {data?.rows.map(row=><tr key={row.id}><td>{row.number}</td><td>{row.date||"—"}</td><td>{row.subject||"—"}</td>
            {template.fields.slice(0,5).map(f=><td key={f.key}>{display(row,f)||"—"}</td>)}
            <td><button type="button" onClick={()=>{setArchiving(false);setSelected(row);}}>查看</button></td></tr>)}</tbody></table>
      </div>
      <Pager page={page} more={(page+1)*PAGE<(data?.total??0)} onChange={setPage}/>
    </OfficeSurface>}
    {design&&<TemplateEditor basedOn={design==="version"?template:undefined} close={()=>setDesign(undefined)}
      save={next=>{setDesign(undefined);setKey(next);reset();bump(n=>n+1);action.setMessage("模板版本已保存。");}}/>}
    {editing!==undefined&&template&&<RecordEditor template={template} row={editing??undefined} close={()=>setEditing(undefined)}
      save={()=>{setEditing(undefined);setSelected(undefined);bump(n=>n+1);action.setMessage("台账记录已保存。");}}/>}
    {selected&&template&&<SheetDialog title={"台账详情 · "+selected.number} close={()=>setSelected(undefined)} className="special-drawer">
      <Feedback error={action.error}/>
      {selected.owner&&<p>关联档案 <Link to={"/"+selected.kind+"?record="+selected.owner}>{selected.subject}</Link></p>}
      <dl className="special-detail">
        <div><dt>业务日期</dt><dd>{selected.date||"—"}</dd></div>
        {template.fields.map(f=><div key={f.key}><dt>{f.label}</dt><dd>{f.kind==="attachment"&&selected.values[f.key]?
          <button type="button" onClick={()=>void action.run(async()=>setFile(await invoke("office_archive_read",{key:selected.values[f.key]})))}>
            {selected.names[f.key]??"预览附件"}</button>:display(selected,f)||"—"}</dd></div>)}
        <div className="special-wide"><dt>备注</dt><dd>{selected.remarks||"—"}</dd></div>
      </dl>
      {!selected.archived&&<div className="special-dialog-actions">
        <button className="archive-primary" type="button" onClick={()=>{setEditing(selected);setSelected(undefined);}}>编辑记录</button>
        <button type="button" onClick={()=>setArchiving(true)}>归档记录</button>
      </div>}
      {archiving&&<div className="special-warning"><p>归档后可在已归档记录中查阅。</p>
        <button type="button" disabled={action.busy} onClick={()=>void action.run(async()=>{
          await invoke("office_ledger_archive",{key:selected.id,revision:selected.revision});
          setSelected(undefined);bump(n=>n+1);
        },"记录已归档。")}>确认归档</button></div>}
    </SheetDialog>}
    {file&&<FilePreview file={file} close={()=>setFile(undefined)}/>}
    {print&&<PaperPreview paper={print} title={print.title} source="ledger" pdfReady={pdf} onPdf={setPdf} close={()=>setPrint(undefined)}/>}
  </OfficePage>;
}
