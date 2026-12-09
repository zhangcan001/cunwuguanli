
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { WorkbenchHeading } from "../Workbench";
import { SheetDialog } from "../specialty/RecordPanel";
import { errorText } from "../archives/model";
import { saveLocalCopy } from "../localFiles";
import { bytesOf, pdfMime } from "./files";
import { printPreferences, systemPrint, withPrintPaper, withPrintSurface } from "./printing";
import type { PrintSource } from "./printing";
import { PdfPreview } from "./PdfPreview";
import type { PdfPrint } from "./PdfPreview";
import "./office.css";

export const PAGE = 25;
export type Selected = { kind: string; id: string; name: string };
export const noSubject: Selected = { kind: "", id: "", name: "" };
export type FileData = { name: string; mime: string; data: string };

export function useAction() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  async function run(action: () => Promise<void>, success?: string) {
    setBusy(true); setError(""); setMessage("");
    try { await action(); if (success) setMessage(success); }
    catch (failure) { setError(errorText(failure)); }
    finally { setBusy(false); }
  }
  return { busy, error, message, run, setError, setMessage };
}

export function Feedback({ error, message }: { error: string; message?: string }) {
  return <>{error && <p className="special-alert" role="alert">{error}</p>}
    {message && <p className="special-notice" role="status">{message}</p>}</>;
}

export function OfficePage({ title, text, actions, section = "综合办公", children }: {
  title: string; text?: string; actions?: ReactNode; section?: string; children: ReactNode;
}) {
  return <div className="business archive specialty office workbench-page desk-sample office-final">
    <WorkbenchHeading section={section} title={title} description={text} actions={actions} />
    {children}
  </div>;
}

export function OfficeSurface({ title, summary, actions, className = "", children }: {
  title: string; summary?: ReactNode; actions?: ReactNode; className?: string; children: ReactNode;
}) {
  return <section className={"panel archive-panel office-surface " + className} aria-label={title}>
    <header className="office-surface-head">
      <div><h2>{title}</h2>{summary && <p>{summary}</p>}</div>
      {actions && <div className="workbench-actions">{actions}</div>}
    </header>
    {children}
  </section>;
}

export function Pager({ page, more, onChange }: { page: number; more: boolean; onChange: (page: number) => void }) {
  return page > 0 || more ? <div className="special-pager">
    <button type="button" disabled={!page} onClick={() => onChange(page - 1)}>上一页</button>
    <span>第 {page + 1} 页</span><button type="button" disabled={!more} onClick={() => onChange(page + 1)}>下一页</button>
  </div> : null;
}

type SubjectOption = { id: string; code: string; name: string };

export function SubjectPicker({ value, change }: { value: Selected; change: (value: Selected) => void }) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<SubjectOption[]>();
  const [error, setError] = useState("");
  useEffect(() => {
    if (!value.kind) return;
    let active = true;
    setItems(undefined);setError("");
    const timeout = window.setTimeout(() => {
      invoke<SubjectOption[]>("office_subjects", { kind: value.kind, query })
        .then(rows => { if (active) setItems(rows); })
        .catch(e => { if (active) setError(errorText(e)); });
    }, query ? 150 : 0);
    return () => { active = false; window.clearTimeout(timeout); };
  },[value.kind,query]);
  return <fieldset className="office-subject">
    <legend>关联档案</legend>
    <div className="special-form-grid">
      <label>档案类型<select value={value.kind} onChange={e => {
        setQuery(""); change({kind:e.target.value,id:"",name:""});
      }}><option value="">无关联</option><option value="residents">个人档案</option><option value="households">家庭档案</option></select></label>
      {value.kind && <>
        <label>查找关联档案<input value={query} onChange={e => setQuery(e.target.value)} maxLength={100} placeholder="档案编号或名称" /></label>
        <label>选择关联档案<select value={value.id} onChange={e => {
          const chosen=items?.find(item=>item.id===e.target.value);
          change({kind:value.kind,id:chosen?.id??"",name:chosen?.name??""});
        }} required>
          <option value="">{items ? "请选择档案" : "正在查找…"}</option>
          {value.id && !items?.some(item=>item.id===value.id) && <option value={value.id}>{value.name}</option>}
          {items?.map(item=><option key={item.id} value={item.id}>{item.name} · {item.code}</option>)}
        </select></label>
      </>}
    </div>
    <Feedback error={error} />
  </fieldset>;
}

export function WordPreview({ data, onReady }: { data: string; onReady?: () => void }) {
  const container=useRef<HTMLDivElement>(null);
  const [failure,setFailure]=useState("");
  useEffect(()=>{
    const node=container.current;
    if(!node)return;
    const mount=document.createElement("div");
    node.replaceChildren(mount);
    let active=true;
    setFailure("");
    void import("docx-preview").then(({renderAsync})=>renderAsync(bytesOf(data),mount,undefined,{
      className:"office-docx",breakPages:true,useBase64URL:true,ignoreLastRenderedPageBreak:false,
      renderAltChunks:false,renderComments:false,renderChanges:false,debug:false,
    })).then(async ()=>{
      await document.fonts.ready;
      await new Promise<void>(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())));
      if(active) onReady?.();
    }).catch(()=>{if(active)setFailure("Word 版式预览无法加载。");});
    return ()=>{active=false;mount.remove();};
  },[data,onReady]);
  return <><Feedback error={failure}/><div className="office-word" aria-label="Word 版式预览" ref={container}/></>;
}

export function FilePreview({ file, close, pdfPrint }: { file: FileData; close: () => void; pdfPrint?: PdfPrint }) {
  const [url,setUrl]=useState("");
  const [word,setWord]=useState(false);
  const action=useAction();
  const head=bytesOf(file.data.slice(0,20));
  const signature=String.fromCharCode(...head.slice(0,5));
  const mime=signature==="%PDF-"?pdfMime:head[0]===137&&head[1]===80&&head[2]===78&&head[3]===71?"image/png":
    head[0]===255&&head[1]===216&&head[2]===255?"image/jpeg":signature==="GIF87"||signature==="GIF89"?"image/gif":"";
  const isWord=file.name.toLowerCase().endsWith(".docx");
  const isText=/\.(txt|csv|md)$/i.test(file.name);
  useEffect(()=>{
    if(!mime||mime===pdfMime)return;
    const uri=URL.createObjectURL(new Blob([bytesOf(file.data)],{type:mime}));
    setUrl(uri);
    return ()=>URL.revokeObjectURL(uri);
  },[file.data,mime]);
  useEffect(()=>{
    if (isWord) void action.run(async()=>{ await invoke("office_validate_word",{data:file.data});setWord(true); });
  // Each preview instance receives one attachment.
  },[isWord,file.data]);
  return <SheetDialog title={"资料预览 · " + file.name} close={close} className="office-preview-dialog">
    <Feedback error={action.error}/>
    {mime===pdfMime&&<PdfPreview data={file.data} label="PDF 文件预览" print={pdfPrint}/>}
    {url&&<img className="office-img" src={url} alt={file.name}/>}
    {word&&<WordPreview data={file.data}/>}
    {isText&&<pre className="office-text">{new TextDecoder().decode(bytesOf(file.data.slice(0,280_000)))}</pre>}
    {!mime&&!isWord&&!isText&&<p>此格式可下载到本地查阅。</p>}
    <div className="special-dialog-actions"><button type="button" onClick={()=>saveLocalCopy(file.name,file.data,file.mime||mime)}>
      下载副本</button></div>
  </SheetDialog>;
}

export type Printable = { title: string; columns: string[]; rows: string[][]; note?: string };
export function PaperPreview({ paper, word, title, source, attachment, close, pdfReady, onPdf }: {
  paper?: Printable; word?: string; title: string; source: PrintSource; attachment?: string;
  close: () => void; pdfReady?: string; onPdf?: (data: string) => void;
}) {
  const [ready,setReady]=useState(!word);
  const setWordReady=useCallback(()=>setReady(true),[]);
  const [showPdf,setShowPdf]=useState(false);
  const content=useRef<HTMLDivElement>(null);
  const action=useAction();
  const pdf=pdfReady;
  const [printer,setPrinter]=useState("");
  useEffect(()=>{
    let live=true;
    void printPreferences(!!word).then(preference=>{if(live)setPrinter(preference.printer);}).catch(()=>{});
    return()=>{live=false;};
  },[!!word]);
  async function printContent<T>(produce:()=>Promise<T>):Promise<T> {
    if(!content.current) throw "打印预览不可用。";
    const copy=content.current.cloneNode(true) as HTMLDivElement;
    copy.hidden=false;
    return withPrintSurface(copy,produce);
  }

  return createPortal(<SheetDialog title="版式和打印预览" close={()=>{if(!action.busy)close();}} className="office-paper-dialog">
    <Feedback error={action.error}/>
    <div className="special-dialog-actions office-paper-tools">
      <button type="button" disabled={!ready||action.busy} className="archive-primary"
        onClick={()=>void action.run(()=>printContent(()=>systemPrint(title,source,attachment)),"已请求系统打印。")}>打印</button>
      {onPdf&&<button type="button" disabled={!ready||action.busy}
        onClick={()=>void action.run(async()=>{
          setShowPdf(false);
          const {paper}=await printPreferences(!!word);
          onPdf(await withPrintPaper(paper,()=>printContent(()=>invoke<string>("office_pdf",{paper}))));
          setShowPdf(true);
        })}>生成 PDF</button>}
      {pdf&&<><button type="button" onClick={()=>setShowPdf(v=>!v)}>{showPdf?"收起 PDF":"预览 PDF"}</button>
        <button type="button" onClick={()=>saveLocalCopy(title+".pdf",pdf,pdfMime)}>下载 PDF</button></>}
    </div>
    {action.message&&<p role="status" className="office-paper-tools">{action.message}</p>}
    {printer&&<p className="special-muted">首选打印机：{printer}。请在打印窗口中确认实际设备。</p>}
    <div className="office-print-content" ref={content} hidden={showPdf&&!!pdf}>
      {word&&<WordPreview data={word} onReady={setWordReady}/>}
      {paper&&<article className="office-report-paper"><h2>{paper.title}</h2>
        {paper.note&&<p>{paper.note}</p>}
        <table aria-label={paper.title}><thead><tr>{paper.columns.map(col=><th key={col} scope="col">{col}</th>)}</tr></thead>
          <tbody>{paper.rows.map((row,i)=><tr key={i}>{row.map((cell,j)=><td key={j}>{cell||"—"}</td>)}</tr>)}</tbody></table>
      </article>}
    </div>
    {showPdf&&pdf&&<PdfPreview data={pdf} label="PDF 成品预览"/>}
  </SheetDialog>,document.body);

}
