
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { SheetDialog } from "../specialty/RecordPanel";
import { encodeFile, saveLocalCopy } from "../localFiles";
import {
  Feedback, FilePreview, OfficePage, OfficeSurface, PAGE, Pager, PaperPreview, SubjectPicker, noSubject, useAction,
} from "./OfficeComponents";
import type { FileData, Selected } from "./OfficeComponents";
import type { PdfPrint } from "./PdfPreview";
import { fillTemplate, inspectTemplate, simpleWord, wordMime } from "./files";

type Variable={key:string;label:string;source:string;required:boolean};
type Template={id:string;name:string;category:string;revision:number;outputType:string;status:string;variables:Variable[]};
type Generated={id:string;title:string;number:string;generatedAt:string;template:string;subject:string;kind:string;subjectId:string;docx:string|null;pdf:string|null};
type Draft={template:Template;data:string;values:Record<string,string>};
const formats:Record<string,string>={docx:"Word",pdf:"PDF",both:"Word 与 PDF"};

function TemplateEditor({ close, refresh }: {close:()=>void;refresh:()=>void}) {
  const [name,setName]=useState("");
  const [category,setCategory]=useState("");
  const [outputType,setOutput]=useState("both");
  const [sources,setSources]=useState<[string,string][]>([]);
  const [variables,setVariables]=useState<Variable[]>([]);
  const [file,setFile]=useState<{name:string;data:string}>();
  const action=useAction();

  useEffect(()=>{
    void invoke<[string,string][]>("office_document_sources").then(setSources)
      .catch(()=>action.setError("无法加载变量来源。"));
  },[]);

  function choose(selected:File){
    setFile(undefined);setVariables([]);
    void action.run(async()=>{
      if(selected.size>8*1024*1024||!selected.name.toLowerCase().endsWith(".docx"))throw "请选择 8 MiB 以内的 DOCX 模板。";
      const data=await encodeFile(selected);
      await invoke("office_validate_word",{data});
      setVariables(inspectTemplate(data).map(key=>({
        key,label:sources.find(([value])=>value===key)?.[1]??key,
        source:sources.some(([value])=>value===key)?key:"manual",required:true,
      })));
      setFile({name:selected.name,data});
    });
  }

  function update(key:string,next:Partial<Variable>){
    setVariables(rows=>rows.map(item=>item.key===key?{...item,...next}:item));
  }

  function save(e:FormEvent){
    e.preventDefault();
    if(!file)return;
    void action.run(async()=>{
      await invoke("office_template_save",{input:{name,category,outputType,filename:file.name,data:file.data,variables}});
      refresh();
    });
  }

  return <SheetDialog title="上传 Word 模板" close={()=>{if(!action.busy)close();}} className="special-drawer">
    <Feedback error={action.error}/>
    <p className="special-muted">模板中的普通花括号变量会自动识别。保持同一类别和名称可建立新版本。</p>
    <p><button type="button" onClick={()=>saveLocalCopy("文书示例模板.docx",
      simpleWord("{title}",["文书编号 {document_no}","关联档案 {resident_name}","正文 {body}","日期 {today}"]),wordMime)}>下载示例模板</button></p>
    <form onSubmit={save}>
      <div className="special-form-grid">
        <label>模板名称<input required maxLength={110} value={name} onChange={e=>setName(e.target.value)}/></label>
        <label>模板类别<input required maxLength={60} value={category} onChange={e=>setCategory(e.target.value)}/></label>
        <label>归档格式<select value={outputType} onChange={e=>setOutput(e.target.value)}>
          {Object.entries(formats).map(([key,title])=><option key={key} value={key}>{title}</option>)}</select></label>
        <label>模板文件<input type="file" accept=".docx" disabled={action.busy} onChange={e=>{
          const selected=e.target.files?.[0];e.target.value="";if(selected)choose(selected);
        }}/></label>
      </div>
      {file&&<p role="status">已校验 {file.name}，识别 {variables.length} 个变量。</p>}
      {variables.map(item=><fieldset className="office-fieldset" key={item.key}><legend>{item.key}</legend>
        <div className="special-form-grid">
          <label>{item.key}变量名称<input required value={item.label} maxLength={80}
            onChange={e=>update(item.key,{label:e.target.value})}/></label>
          <label>{item.key}取值来源<select value={item.source} onChange={e=>update(item.key,{source:e.target.value})}>
            {sources.map(([key,title])=><option key={key} value={key}>{title}</option>)}</select></label>
          <label className="archive-check"><input type="checkbox" checked={item.required}
            onChange={e=>update(item.key,{required:e.target.checked})}/>{item.key}必填</label>
        </div></fieldset>)}
      <div className="special-dialog-actions"><button className="archive-primary" disabled={action.busy||!file}>保存模板</button></div>
    </form>
  </SheetDialog>;
}

function Composer({ template, close, archived }: {template:Template;close:()=>void;archived:()=>void}) {
  const [title,setTitle]=useState(template.name);
  const [number,setNumber]=useState("");
  const [subject,setSubject]=useState<Selected>(noSubject);
  const [draft,setDraft]=useState<Draft>();
  const [values,setValues]=useState<Record<string,string>>({});
  const [word,setWord]=useState<string>();
  const [pdf,setPdf]=useState<string>();
  const [showPaper,setShowPaper]=useState(false);
  const action=useAction();
  const input={template:template.id,kind:subject.kind,subject:subject.id,title,number};
  const wantsPdf=template.outputType!=="docx";
  const wantsWord=template.outputType!=="pdf";

  function clear(){setDraft(undefined);setWord(undefined);setPdf(undefined);}

  function prepare(e:FormEvent){
    e.preventDefault();clear();
    void action.run(async()=>{
      const next=await invoke<Draft>("office_document_prepare",{input});
      const names=inspectTemplate(next.data);
      if(names.length!==next.template.variables.length||names.some(key=>!next.template.variables.some(v=>v.key===key)))
        throw "模板变量与保存的配置不一致，请上传并保存新的模板版本。";
      setDraft(next);setValues(next.values);
    });
  }

  function render(){
    if(!draft)return;
    void action.run(async()=>{
      const missing=template.variables.find(item=>item.required&&!values[item.key]?.trim());
      if(missing)throw "请填写必填变量 " + missing.label + "。";
      const rendered=fillTemplate(draft.data,values);
      await invoke("office_validate_word",{data:rendered});
      setWord(rendered);setPdf(undefined);setShowPaper(true);
    });
  }

  function save(){
    if(!word||wantsPdf&&!pdf)return;
    void action.run(async()=>{
      await invoke("office_document_archive",{data:{input,docx:wantsWord?word:null,pdf:wantsPdf?pdf:null}});
      archived();
    });
  }

  return <>
    <SheetDialog title="生成文书" close={()=>{if(!action.busy)close();}} className="special-drawer">
      <Feedback error={action.error} message={action.message}/>
      <form onSubmit={prepare}><fieldset disabled={action.busy}>
        <div className="special-form-grid">
          <label>文书标题<input value={title} onChange={e=>{setTitle(e.target.value);clear();}} maxLength={140} required/></label>
          <label>文书编号<input value={number} onChange={e=>{setNumber(e.target.value);clear();}} maxLength={80} required/></label>
        </div>
        <SubjectPicker value={subject} change={next=>{setSubject(next);clear();}}/>
        <div className="special-dialog-actions"><button disabled={action.busy}>填充模板变量</button></div>
      </fieldset></form>
      {draft&&<section aria-label="编辑文书变量">
        <div className="special-form-grid">{template.variables.map(item=>
          <label key={item.key}>{item.label} ({item.key}){item.required&&" *"}
            <textarea rows={2} disabled={action.busy} value={values[item.key]??""} maxLength={4000} onChange={e=>{
              setValues(prev=>({...prev,[item.key]:e.target.value}));setWord(undefined);setPdf(undefined);
            }}/></label>)}</div>
        <div className="special-dialog-actions">
          <button type="button" className="archive-primary" disabled={action.busy} onClick={render}>生成 Word 预览</button>
          {word&&<button type="button" onClick={()=>setShowPaper(true)}>打开版式预览</button>}
          {word&&wantsWord&&<button type="button" onClick={()=>saveLocalCopy(number+".docx",word,wordMime)}>下载 Word</button>}
          <button type="button" disabled={action.busy||!word||(wantsPdf&&!pdf)} onClick={save}>归档生成件</button>
        </div>
        {word&&wantsPdf&&!pdf&&<p className="special-muted">在版式预览中生成 PDF 后即可归档。</p>}
      </section>}
    </SheetDialog>
    {showPaper&&word&&<PaperPreview word={word} title={title} source="document" pdfReady={pdf}
      onPdf={wantsPdf?setPdf:undefined} close={()=>setShowPaper(false)}/>}
  </>;
}

export function DocumentsPage(){
  const [params,setParams]=useSearchParams();
  const [view,setView]=useState(params.has("record")?"history":"templates");
  const record=params.get("record");
  const templateKey=params.get("template");
  const [query,setQuery]=useState("");
  const [search,setSearch]=useState("");
  const [page,setPage]=useState(0);
  const [templates,setTemplates]=useState<Template[]>([]);
  const [history,setHistory]=useState<Generated[]>([]);
  const [rev,bump]=useState(0);
  const [upload,setUpload]=useState(false);
  const [composing,setComposing]=useState<Template>();
  const [file,setFile]=useState<{data:FileData; pdfPrint?:PdfPrint}>();
  const [print,setPrint]=useState<{file:FileData;title:string;key:string}>();
  const action=useAction();

  useEffect(()=>{
    let active=true;
    const task=view==="templates"?invoke<Template[]>("office_templates",{query:search,offset:page*PAGE,record:templateKey})
      .then(rows=>{if(active)setTemplates(rows);}):invoke<Generated[]>("office_documents",{query:search,offset:page*PAGE,record})
      .then(rows=>{if(active)setHistory(rows);});
    task.catch(()=>{if(active)action.setError("无法读取文书记录。");});
    return()=>{active=false;};
  },[view,search,page,rev,record,templateKey]);

  function chooseView(next:string){
    setParams({});setView(next);setPage(0);setSearch("");setQuery("");
  }

  return <OfficePage title="证明及文书" text="先选模板生成文书，归档后可预览、下载或打印。">
    <Feedback error={action.error} message={action.message}/>
    <div className="office-view-tabs" role="group" aria-label="文书栏目">
      <button type="button" aria-pressed={view==="templates"} onClick={()=>chooseView("templates")}>模板库</button>
      <button type="button" aria-pressed={view==="history"} onClick={()=>chooseView("history")}>文书历史</button>
    </div>
    <OfficeSurface title={view==="templates"?"文书模板":"生成件归档"}
      summary={view==="templates"?"使用模板开始填制；旧版本留存，不会覆盖已生成文书。":"查询已归档的 Word 或 PDF 成品。"}
      actions={view==="templates"&&<button type="button" className="archive-primary" onClick={()=>setUpload(true)}>上传模板</button>}>
      <form className="archive-tools office-filter" onSubmit={e=>{e.preventDefault();setSearch(query);setPage(0);}}>
        <label className="office-search">搜索文书<input maxLength={100} value={query} autoComplete="off" onChange={e=>setQuery(e.target.value)}/></label>
        <button className="archive-primary">查询</button>
        {(record||templateKey)&&<button type="button" onClick={()=>chooseView(view)}>查看全部</button>}
      </form>
      <div className="archive-table">
        {view==="templates"?<table aria-label="文书模板"><thead><tr>{["模板","类别","版本","归档格式","状态","操作"]
          .map(col=><th key={col} scope="col">{col}</th>)}</tr></thead><tbody>
          {!templates.length&&<tr><td colSpan={6}>暂无模板。可上传常用 Word 模板。</td></tr>}
          {templates.map(row=><tr key={row.id}><td className="office-key">{row.name}</td><td>{row.category}</td><td>v{row.revision}</td>
            <td>{formats[row.outputType]}</td><td><span className="workbench-status" data-status={row.status}>{row.status==="active"?"有效":"历史版本"}</span></td><td>
            {row.status==="active"&&<button type="button" onClick={()=>setComposing(row)}>使用模板</button>}</td></tr>)}
        </tbody></table>:
        <table aria-label="文书历史"><thead><tr>{["文书编号","标题","模板","关联档案","生成时间","生成件"]
          .map(col=><th key={col} scope="col">{col}</th>)}</tr></thead><tbody>
          {!history.length&&<tr><td colSpan={6}>暂无已归档文书。</td></tr>}
          {history.map(row=><tr key={row.id}><td className="office-number">{row.number}</td><td className="office-key">{row.title}</td><td>{row.template}</td>
            <td>{row.subjectId?<Link to={"/"+row.kind+"?record="+row.subjectId}>{row.subject}</Link>:"—"}</td>
            <td className="desk-date">{new Date(row.generatedAt).toLocaleString("zh-CN")}</td><td className="office-table-actions">
              {([["Word",row.docx],["PDF",row.pdf]] as const).map(([label,key])=>key&&<button key={key} type="button" disabled={action.busy}
                onClick={()=>void action.run(async()=>setFile({
                  data:await invoke<FileData>("office_archive_read",{key}),
                  pdfPrint:label==="PDF"?{title:row.title,attachment:key}:undefined,
                }))}>{label}</button>)}
              {row.docx&&<button type="button" disabled={action.busy} onClick={()=>void action.run(async()=>{
                setPrint({file:await invoke<FileData>("office_archive_read",{key:row.docx}),title:row.title,key:row.docx!});
              })}>打印文书</button>}
            </td></tr>)}
        </tbody></table>}
      </div>
      <Pager page={page} more={(view==="templates"?templates:history).length===PAGE} onChange={setPage}/>
    </OfficeSurface>
    {upload&&<TemplateEditor close={()=>setUpload(false)} refresh={()=>{setUpload(false);chooseView("templates");bump(n=>n+1);}}/>}
    {composing&&<Composer template={composing} close={()=>setComposing(undefined)}
      archived={()=>{setComposing(undefined);chooseView("history");bump(n=>n+1);action.setMessage("文书已加密归档。");}}/>}
    {file&&<FilePreview file={file.data} pdfPrint={file.pdfPrint} close={()=>setFile(undefined)}/>}
    {print&&<PaperPreview word={print.file.data} title={print.title} source="document" attachment={print.key} close={()=>setPrint(undefined)}/>}
  </OfficePage>;
}
