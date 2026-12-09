
import { Channel, invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { WorkbenchHeading } from "../Workbench";
import { errorText } from "../archives/model";
import { encodeFile, saveLocalCopy } from "../localFiles";
import "../archives/archives.css";
import "./spreadsheet.css";

type Target = "residents" | "households" | "household_members";
type View = "import" | "batches" | "export";
type Field = { key: string; label: string; required: boolean; importable: boolean; exportable: boolean };
type Mapping = Record<string, number>;
import { HeaderSelection, type DetectedHeaders, type HeaderRange } from "./HeaderSelection";
type Template = { name: string; headers: string[]; mapping: Mapping };
type FileSource = { name: string; data: string; sheets: string[] };
type Outcome = "insert" | "update" | "unchanged" | "duplicate" | "invalid";
type Preview = {
  token: string | null;
  counts: Record<Outcome, number>;
  rows: { row: number; number: string; name: string; outcome: Outcome; detail: string }[];
};
type Progress = { stage: "read" | "check" | "write"; complete: number; total: number };
type Batch = {
  id: string; file: string; module: Target; sheet: string; status: "committed" | "reverted";
  total: number; inserted: number; updated: number; invalid: number; finishedAt: string; revertedAt: string | null;
};

type BatchReview = {
  layout: { header: HeaderRange; mapping: Mapping };
  issues: { row: number; fields: string; reason: string; resolved: boolean; outcome: "invalid" | "duplicate" }[];
  canRetry: boolean;
};
const targets: Record<Target, string> = { residents: "村民档案", households: "家庭档案", household_members: "家庭成员关系" };
const views: Record<View, string> = { import: "导入表格", batches: "导入批次", export: "导出 XLSX" };
const outcomes: Record<Outcome, string> = {
  insert: "新增", update: "更新", unchanged: "无变化", duplicate: "疑似重复", invalid: "异常",
};
const sizeLimit = 8 * 1024 * 1024;
const pageSize = 25;

interface PreviewProps {
  result: Preview;
  busy: boolean;
  onCommit: () => void;
  onBack: () => void;
  issueActions: ReactNode;
}

function PreviewTable({ result, busy, onCommit, onBack, issueActions }: PreviewProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, [result]);
  const [filter, setFilter] = useState<Outcome | "all">("all");
  const skipped = result.counts.invalid + result.counts.duplicate;
  const [page, setPage] = useState(0);
  const rows = result.rows.filter(row => filter === "all" || row.outcome === filter);
  const totalPages = Math.max(1, Math.ceil(rows.length / pageSize));

  return <section className="panel archive-panel desk-preview" aria-labelledby="spreadsheet-preview-title">
    <div className="sheet-panel-head">
      <div>
        <h2 id="spreadsheet-preview-title" ref={heading} tabIndex={-1}>检查导入预览</h2>
        <p>尚未写入档案。请核对变更，身份证和联系电话不会显示原值。</p>
      </div>
      <div className="workbench-actions">
        <button type="button" disabled={busy} onClick={onBack}>返回字段映射</button>
        <button className="archive-primary" type="button" disabled={busy || !result.token} onClick={onCommit}>确认导入</button>
      </div>
    </div>
    <div className="sheet-counts" role="group" aria-label="按预览结果筛选">
      <button type="button" aria-pressed={filter === "all"} onClick={() => { setFilter("all"); setPage(0); }}>
        全部 <strong>{result.rows.length}</strong>
      </button>
      {Object.entries(outcomes).map(([outcome, label]) => {
        const key = outcome as Outcome;
        return <button key={key} type="button" aria-pressed={filter === key}
          onClick={() => { setFilter(key); setPage(0); }}>
          {label} <strong>{result.counts[key]}</strong>
        </button>;
      })}
    </div>
    {!!skipped && <div className="sheet-notice desk-issue" role="status">
      <p>{result.token ? "将只写入可独立通过的数据，" + skipped + " 行异常或疑似重复的数据不会写入。" :
        "有 " + skipped + " 行需要核对。可导出异常清单后修正原表，或返回字段映射调整导入范围。"}</p>
    </div>}
    {!result.token && !skipped && <p className="sheet-notice" role="status">已有档案与源表一致，无需导入。</p>}
    {issueActions}
    <div className="archive-table">
      <table aria-label="预览结果">
        <thead><tr>{["原表行号", "档案编号", "档案名称", "结果", "说明"].map(name =>
          <th key={name} scope="col">{name}</th>)}</tr></thead>
        <tbody>
          {rows.slice(page * pageSize, (page + 1) * pageSize).map(row => <tr key={row.row}>
            <td>{row.row}</td><td>{row.number || "—"}</td><td>{row.name || "—"}</td>
            <td><span className={"sheet-status " + row.outcome}>{outcomes[row.outcome]}</span></td><td>{row.detail}</td>
          </tr>)}
          {!rows.length && <tr><td colSpan={5}>此筛选条件下没有记录。</td></tr>}
        </tbody>
      </table>
    </div>
    {totalPages > 1 && <div className="sheet-pager">
      <button type="button" disabled={page === 0} onClick={() => setPage(page - 1)}>上一页</button>
      <span>第 {page + 1} / {totalPages} 页</span>
      <button type="button" disabled={page + 1 >= totalPages} onClick={() => setPage(page + 1)}>下一页</button>
    </div>}
  </section>;
}

export function SpreadsheetPage() {
  const [params,setParams] = useSearchParams();
  const linkedBatch=params.get("batch");
  const fromResidents = params.get("from") === "residents";
  const [view, setView] = useState<View>(linkedBatch?"batches":"import");
  useEffect(()=>{if(linkedBatch)setView("batches");},[linkedBatch]);
  const [target, setTarget] = useState<Target>("residents");
  const [fields, setFields] = useState<Field[]>([]);
  const [file, setFile] = useState<FileSource>();
  const [sheet, setSheet] = useState("");
  const [headers, setHeaders] = useState<string[]>();
  const [detected, setDetected] = useState<DetectedHeaders>();
  const [headerRange, setHeaderRange] = useState<HeaderRange>();
  const [mapping, setMapping] = useState<Mapping>({});
  const [preview, setPreview] = useState<Preview>();
  const [showMapping, setShowMapping] = useState(false);
  const [sourceOpen, setSourceOpen] = useState(false);
  const heading = useRef<HTMLDivElement>(null);
  const sourceVisible = !detected || detected.needsHeaderConfirmation || sourceOpen;
  const reviewing = !!preview && !showMapping && !sourceVisible;
  const step = sourceVisible ? 0 : reviewing ? 2 : 1;
  const [validOnly,setValidOnly]=useState(false);
  const [includeOriginal,setIncludeOriginal]=useState(false);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [templateName, setTemplateName] = useState("");
  const [batchPage, setBatchPage] = useState(0);
  const [batches, setBatches] = useState<Batch[]>();
  const [undoing, setUndoing] = useState<Batch>();
  const [review, setReview] = useState<{batch: Batch; data: BatchReview | null}>();
  const [reviewPage, setReviewPage] = useState(0);
  const [retry, setRetry] = useState<{batch: Batch; data: BatchReview}>();
  const [columns, setColumns] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const activeJob = useRef<string | undefined>(undefined);
  const [jobProgress, setJobProgress] = useState<Progress>();
  const [cancelling, setCancelling] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [batchRevision, refreshBatches] = useState(0);

  useEffect(() => {
    let current = true;
    setFields([]);
    setColumns([]);
    setTemplates([]);
    invoke<Field[]>("spreadsheet_fields", { target }).then(rows => {
      if (!current) return;
      setFields(rows);
      setColumns(rows.filter(row => (row.required || row.key === "archive_no") && row.exportable).map(row => row.key));
    }).catch((failure: unknown) => { if (current) setError(errorText(failure)); });
    invoke<Template[]>("spreadsheet_templates", { target }).then(rows => {
      if (current) setTemplates(rows);
    }).catch((failure: unknown) => { if (current) setError(errorText(failure)); });
    return () => { current = false; };
  }, [target]);

  useEffect(() => {
    if (view !== "batches") return;
    let current = true;
    setBatches(undefined);
    invoke<Batch[]>("spreadsheet_batches", { offset: linkedBatch?0:batchPage * pageSize, batch:linkedBatch }).then(rows => {
      if (current) setBatches(rows);
    }).catch((failure: unknown) => {
      if (current) {
        setBatches([]);
        setError(errorText(failure));
      }
    });
    return () => { current = false; };
  }, [view, batchPage, batchRevision,linkedBatch]);

  useEffect(() => () => {
    if (activeJob.current) void invoke("spreadsheet_cancel", { jobId: activeJob.current }).catch(() => undefined);
  }, []);

  const request = file && detected && !detected.needsHeaderConfirmation &&
    { target, name: file.name, data: file.data, sheet, mapping, headerRange };
  const relevantTemplates = headers ? templates.filter(t => t.headers.length === headers.length &&
    t.headers.every((value, i) => value === headers[i])) : [];

  async function run(action: () => Promise<void>) {
    setError("");
    setMessage("");
    setBusy(true);
    try { await action(); }
    catch (failure) { setError(errorText(failure)); }
    finally { setBusy(false); }
  }

  async function importJob<T>(command: string, args: Record<string, unknown>) {
    const jobId = crypto.randomUUID();
    const progress = new Channel<Progress>();
    progress.onmessage = value => { if (activeJob.current === jobId) setJobProgress(value); };
    activeJob.current = jobId;
    setJobProgress({ stage: "read", complete: 0, total: 0 });
    setCancelling(false);
    try {
      return await invoke<T>(command, { ...args, jobId, progress });
    } finally {
      activeJob.current = undefined;
      setJobProgress(undefined);
    }
  }

  function cancelImport() {
    const jobId = activeJob.current;
    if (!jobId) return;
    setCancelling(true);
    void invoke("spreadsheet_cancel", { jobId }).catch((failure: unknown) => {
      setError(errorText(failure));
      setCancelling(false);
    });
  }

  async function loadHeaders(source: FileSource, name: string, destination: Target, range?: HeaderRange) {
    setSheet(name);
    setHeaderRange(range);
    setShowMapping(false);
    setIncludeOriginal(false);
    setValidOnly(false);
    setDetected(undefined);
    setHeaders(undefined);
    setMapping({});
    setPreview(undefined);
    const result = await invoke<DetectedHeaders>("spreadsheet_headers", {
      target: destination, name: source.name, data: source.data, sheet: name, headerRange: range,
    });
    setSourceOpen(false);
    setDetected(result);
    setHeaders(result.headers);
    setMapping(result.mapping);
    if (!retry && !result.needsHeaderConfirmation && fromResidents && destination === "residents" && Object.hasOwn(result.mapping, "name")) {
      const request = { target: destination, name: source.name, data: source.data, sheet: name, mapping: result.mapping, headerRange: range };
      setPreview(await importJob<Preview>("spreadsheet_preview", { request, validOnly:false }));
    }
  }

  async function chooseFile(source: File) {
    setFile(undefined);
    setSheet("");
    setDetected(undefined);
    setHeaders(undefined);
    setMapping({});
    setPreview(undefined);
    await run(async () => {
      if (source.size > sizeLimit) throw "单个文件上限为 8 MiB。";
      const data = await encodeFile(source);
      const sheets = await invoke<string[]>("spreadsheet_inspect", { name: source.name, data });
      const opened = { name: source.name, data, sheets };
      setFile(opened);
      if (retry) {
        const originalSheet = retry.batch.sheet;
        if (!sheets.includes(originalSheet)) throw "找不到原工作表，请选用原表的修正副本。";
        await loadHeaders(opened, originalSheet, retry.batch.module, retry.data.layout.header);
        setMapping(retry.data.layout.mapping);
      } else await loadHeaders(opened, sheets[0], target);
    });
  }

  function changeTarget(next: Target) {
    setTarget(next);
    setTemplateName("");
    setError("");
    setMessage("");
    if (file) void run(() => loadHeaders(file, sheet, next));
  }

  function changeMapping(key: string, index: string) {
    const next = { ...mapping };
    if (index === "") delete next[key];
    else next[key] = Number(index);
    setMapping(next);
    setPreview(undefined);
  }

  function generatePreview() {
    if (!request) return;
    setPreview(undefined);
    setShowMapping(false);
    void run(async () => setPreview(await importJob<Preview>("spreadsheet_preview", { request, validOnly, retryBatch: retry?.batch.id })));
  }

  function commit() {
    if (!request || !preview?.token) return;
    void run(async () => {
      const { token, counts } = preview;
      setPreview(undefined);
      await importJob<string>("spreadsheet_commit", { request, token, validOnly, retryBatch: retry?.batch.id });
      setRetry(undefined);
      setReview(undefined);
      refreshBatches(n => n + 1);
      setFile(undefined);
      setSheet("");
      setDetected(undefined);
      setSourceOpen(false);
      setHeaders(undefined);
      setMapping({});
      setBatchPage(0);
      setView("batches");
      setMessage((retry ? "异常行补录完成：新增 " : "已导入：新增 ") + counts.insert + " 条，更新 " + counts.update + " 条。" +
        ((counts.invalid + counts.duplicate) ? " 部分完成：还有 " + (counts.invalid+counts.duplicate) + " 条未纳入。" : ""));
    });
  }

  function saveTemplate() {
    if (!request) return;
    void run(async () => {
      await invoke("spreadsheet_save_template", { ...request, templateName });
      setTemplateName("");
      setTemplates(await invoke<Template[]>("spreadsheet_templates", { target }));
      setMessage("映射模板已保存。");
    });
  }

  function applyTemplate(name: string) {
    const selected = relevantTemplates.find(template => template.name === name);
    if (!selected) return;
    setMapping(selected.mapping);
    setPreview(undefined);
  }

  function undo(batch: Batch) {
    void run(async () => {
      await invoke("spreadsheet_undo", { batch: batch.id });
      setUndoing(undefined);
      setReview(undefined);
      refreshBatches(n => n + 1);
      setMessage("批次已撤销。");
    });
  }

  function download() {
    void run(async () => {
      const encoded = await invoke<string>("spreadsheet_export", { target, columns, query });
      saveLocalCopy(targets[target] + "导出.xlsx", encoded,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
      setMessage("已生成导出文件。");
    });
  }

  function openReview(batch: Batch) {
    setReview(undefined); setReviewPage(0);
    void run(async () => setReview({batch, data:await invoke<BatchReview | null>("spreadsheet_batch_review", { batch:batch.id })}));
  }

  function startRetry(batch: Batch, data: BatchReview) {
    setRetry({batch, data});
    setTarget(batch.module);
    setView("import");
    setReview(undefined);
    setFile(undefined); setSheet(""); setDetected(undefined); setHeaders(undefined);
    setMapping({}); setPreview(undefined); setValidOnly(false); setError(""); setMessage("");
    setSourceOpen(true);
  }

  const targetControl = <label>档案类型
    <select value={target} disabled={busy || fromResidents || !!retry} onChange={(e) => changeTarget(e.target.value as Target)}>
      {Object.entries(targets).filter(([key]) => view !== "export" || key !== "household_members").map(([key, name]) => <option value={key} key={key}>{name}</option>)}
    </select>
  </label>;

  function switchView(next: View) {
    setView(next); setUndoing(undefined); setReview(undefined); setError(""); setMessage("");
    const main = heading.current?.closest("main");
    if (main) main.scrollTop = 0;
  }

  return <div className="business archive sheet-page workbench-page desk-sample" ref={heading}>
    <WorkbenchHeading section="综合办公" title={fromResidents ? "导入村民名册" : "Excel 导入导出"}
      description={fromResidents ? "选表后先识别字段，核对无误再写入村民档案。" : "先核对预览，再确认导入。原始表格保持只读。"}
      actions={fromResidents && <Link className="archive-import" to="/residents">返回村民档案</Link>} />
    <div className="sheet-tabs" role="group" aria-label="表格操作">
      {Object.entries(views).filter(([key]) => key !== "export" || target !== "household_members").map(([key, name]) => <button key={key} type="button" disabled={busy}
        aria-pressed={view === key} onClick={() => switchView(key as View)}>{name}</button>)}
    </div>
    {error && <p className="sheet-notice sheet-error" role="alert">{error}</p>}
    {message && <p className="sheet-notice" role="status">{message}</p>}
    {jobProgress && <div className="sheet-notice sheet-job">
      <label>{ { read: "正在读取工作表", check: "正在核对数据", write: "正在写入档案" }[jobProgress.stage] }
        <progress aria-label="表格处理进度" value={jobProgress.total ? jobProgress.complete : undefined}
          max={jobProgress.total || 1} />
      </label>
      <button type="button" disabled={cancelling} onClick={cancelImport}>{cancelling ? "正在取消…" : "取消任务"}</button>
    </div>}
    {busy && !jobProgress && <p className="sheet-notice" role="status">正在处理，请稍候…</p>}

    {view === "import" && <>
      {retry && <div className="sheet-notice" role="status">
        <strong>仅补录 {retry.data.issues.filter(issue=>!issue.resolved).length} 个异常行</strong>
        <p>选用「{retry.batch.file}」的修正副本。只改异常行，不要排序、增删行或调整已通过的数据。</p>
        <button type="button" disabled={busy} onClick={() => {
          setRetry(undefined); setFile(undefined); setDetected(undefined); setHeaders(undefined); setPreview(undefined);
          switchView("batches");
        }}>取消补录</button>
      </div>}
      <ol className="sheet-steps" aria-label="导入步骤">{["选择来源", "字段映射", "核对并导入"].map((name, index) =>
        <li key={name} aria-current={index === step ? "step" : undefined} data-done={index < step}>
          <span aria-hidden="true">{index < step ? "✓" : index + 1}</span> {name}
        </li>)}</ol>
      {file && !sourceVisible && <div className="desk-source-summary">
        <div><span className="desk-source-caption">当前来源</span><strong>{file.name}</strong><span>工作表：{sheet} · {targets[target]}</span></div>
        <button type="button" disabled={busy} aria-expanded={false} aria-controls="spreadsheet-source"
          onClick={() => setSourceOpen(true)}>更换来源</button>
      </div>}
      <section className="panel archive-panel desk-source-panel" id="spreadsheet-source" aria-label="选择来源" hidden={!sourceVisible}>
        <div className="sheet-panel-head">
          <div><h2>选择来源</h2><p>支持 XLSX、XLS 和 UTF-8 CSV。单个文件上限为 8 MiB。</p></div>
          {file && detected && !detected.needsHeaderConfirmation && <button type="button" disabled={busy}
            onClick={() => setSourceOpen(false)}>返回{preview && !showMapping ? "导入预览" : "字段映射"}</button>}
        </div>
        <div className="sheet-form">
          {targetControl}
          <label>源表格
            <input type="file" accept=".xlsx,.xls,.csv" disabled={busy} onChange={e => {
              const selected = e.target.files?.[0];
              e.target.value = "";
              if (selected) void chooseFile(selected);
            }} />
          </label>
          {file && <label>工作表
            <select value={sheet} disabled={busy || !!retry} onChange={e => void run(() => loadHeaders(file, e.target.value, target))}>
              {file.sheets.map(name => <option key={name}>{name}</option>)}
            </select>
          </label>}
        </div>
        {target === "household_members" && <p className="sheet-muted">先导入村民档案，再选择家庭关系所在工作表。填写家庭编号、关系和已有个人档案编号或身份证。新家庭需有唯一户主。迁户或变更关系请使用已有家庭流程。</p>}
        {file && <p className="sheet-muted sheet-source">已选择 <strong>{file.name}</strong></p>}
        {file && detected && !retry && <HeaderSelection result={detected} busy={busy}
          key={sheet + ":" + detected.header.start + ":" + detected.header.end + ":" + !!headerRange}
          onApply={range => void run(() => loadHeaders(file, sheet, target, range))} />}
      </section>
      {headers && <section className="panel archive-panel desk-sheet-mapping" aria-label="字段映射" hidden={sourceVisible || reviewing}>
        <div className="sheet-panel-head">
          <div>
            <h2>字段映射</h2>
            <p>请核对识别到的列，未能唯一确定的字段可手动选择。更新时，空白或未映射字段保留原值。</p>
            {target === "residents" && <p>新村民自动获得 LBC 四位编号，原编号可用于匹配。身份证、电话和原有编号请保留为文本列。</p>}
          </div>
          <div className="workbench-actions">
            {preview && <button type="button" disabled={busy} onClick={() => setShowMapping(false)}>返回导入预览</button>}
            <button type="button" className="archive-primary" disabled={busy || !request || !fields.length} onClick={generatePreview}>生成预览</button>
          </div>
        </div>
        <div className="desk-import-options" hidden={!!retry}>
          <label className="archive-check"><input type="checkbox" checked={validOnly} disabled={busy}
            onChange={event => { setValidOnly(event.target.checked); setPreview(undefined); }} />仅提交可独立通过的数据</label>
          <p>默认整批检查；勾选后仍需重新预览，确认实际将写入哪些行。</p>
        </div>
        {!retry && relevantTemplates.length > 0 && <label className="sheet-template-select">已有模板
          <select value="" disabled={busy} onChange={e => applyTemplate(e.target.value)}>
            <option value="">选择匹配当前表头的模板</option>
            {relevantTemplates.map(t => <option key={t.name}>{t.name}</option>)}
          </select>
        </label>}
        <div className="sheet-form sheet-map">
          {fields.filter(field => field.importable).sort((a, b) => Number(b.required) - Number(a.required)).map(field => <label key={field.key}>
            <span>{field.label} {field.required && <small className="sheet-required">必映射</small>}</span>
            <select value={mapping[field.key] ?? ""} disabled={busy || !!retry}
              onChange={e => changeMapping(field.key, e.target.value)}>
              <option value="">跳过此字段</option>
              {headers.map((value, index) => <option key={index} value={index}
                disabled={Object.entries(mapping).some(([key, column]) => key !== field.key && column === index)}>
                {index + 1} 列 · {value || "空白表头"}{detected?.suggestions?.[field.key]?.includes(index) ? "（可能对应，须手动选择）" : ""}
              </option>)}
            </select>
          </label>)}
        </div>
        <div className="archive-tools sheet-template" hidden={!!retry}>
          <label>模板名称<input maxLength={60} value={templateName} disabled={busy}
            onChange={e => setTemplateName(e.target.value)} placeholder="保存常用映射" /></label>
          <button type="button" disabled={busy || !request || !templateName.trim()} onClick={saveTemplate}>保存映射模板</button>
        </div>
      </section>}
      {reviewing && preview && <PreviewTable result={preview} busy={busy} onCommit={commit} onBack={() => setShowMapping(true)}
        issueActions={!retry && request && preview.counts.invalid + preview.counts.duplicate > 0 && <details className="desk-issue-export">
          <summary>导出异常清单</summary>
          <div className="archive-tools">
            <label className="archive-check"><input type="checkbox" checked={includeOriginal} disabled={busy}
              onChange={event => setIncludeOriginal(event.target.checked)} />包含原值，可能含身份证、电话等敏感信息</label>
            <button type="button" disabled={busy} onClick={() => void run(async () => {
              const data = await invoke<string>("spreadsheet_export_issues", { request, includeOriginal });
              saveLocalCopy("导入异常清单.xlsx", data, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
            })}>导出异常清单 XLSX</button>
          </div>
        </details>} />}
    </>}

    {view === "batches" && <section className="panel archive-panel" aria-label="批次记录">
      {linkedBatch&&<button type="button" onClick={()=>{setParams({});setBatchPage(0);}}>查看全部导入批次</button>}
      <div className="sheet-panel-head">
        <div><h2>批次记录</h2><p>档案或相关记录发生后续变动时，系统会保留整批现状。</p></div>
      </div>
      {review && <section className="sheet-notice" aria-label="批次异常明细">
        <div className="sheet-panel-head">
          <h3>{review.batch.file} · 异常明细</h3>
          <div className="workbench-actions">
            {review.data?.canRetry && <button type="button" className="archive-primary" disabled={busy}
              onClick={() => { if (review.data) startRetry(review.batch, review.data); }}>只补录异常行</button>}
            <button type="button" onClick={() => setReview(undefined)}>关闭明细</button>
          </div>
        </div>
        {review.data ? <>
          <div className="archive-table"><table aria-label="异常行">
            <thead><tr>{["原表行号", "异常字段", "原因", "处理结果"].map(label => <th scope="col" key={label}>{label}</th>)}</tr></thead>
            <tbody>{review.data.issues.slice(reviewPage * pageSize, (reviewPage + 1) * pageSize).map(issue => <tr key={issue.row}>
              <td>{issue.row}</td><td>{issue.fields || "整行校验"}</td><td>{issue.reason}</td>
              <td>{review.batch.status === "reverted" ? "原批次已撤销" : issue.resolved ? "已补录" : outcomes[issue.outcome] + "，待处理"}</td>
            </tr>)}</tbody>
          </table></div>
          {review.data.issues.length > pageSize && <div className="sheet-pager">
            <button type="button" disabled={reviewPage === 0} onClick={() => setReviewPage(p=>p-1)}>上一页异常</button>
            <span>第 {reviewPage+1} 页</span>
            <button type="button" disabled={(reviewPage+1)*pageSize >= review.data.issues.length}
              onClick={() => setReviewPage(p=>p+1)}>下一页异常</button>
          </div>}
        </> : <p>旧批次未保留逐行明细。可用原表重新预览核对，不会自动写入。</p>}
      </section>}
      {undoing && <div className="sheet-notice" role="group" aria-label="确认撤销批次">
        <p>撤销 <strong>{undoing.file}</strong>？该批次新增的档案将移除，更新的档案将恢复导入前的值。</p>
        <div className="archive-tools archive-actions">
          <button type="button" disabled={busy} onClick={() => setUndoing(undefined)}>取消</button>
          <button className="archive-primary" type="button" disabled={busy} onClick={() => undo(undoing)}>确认撤销</button>
        </div>
      </div>}
      <div className="archive-table">
        <table aria-label="导入批次">
          <thead><tr>{["来源文件 / 工作表", "档案类型", "提交时间", "行数", "状态", "操作"].map(name =>
            <th key={name} scope="col">{name}</th>)}</tr></thead>
          <tbody>
            {!batches?.length && <tr><td colSpan={6}>{batches ? "暂无批次记录。" : "正在读取批次…"}</td></tr>}
            {batches?.map(batch => <tr key={batch.id}>
              <td><strong>{batch.file}</strong><br />{batch.sheet || "—"}</td>
              <td>{targets[batch.module]}</td>
              <td className="desk-date">{new Date(batch.finishedAt).toLocaleString("zh-CN")}</td>
              <td>共 {batch.total} · 新增 {batch.inserted} · 更新 {batch.updated}</td>
              <td><span className={"sheet-status " + (batch.status === "committed" ? "insert" : "unchanged")}>
                {batch.status === "committed" ? (batch.invalid ? "部分完成" : "已提交") : "已撤销"}
              </span></td>
              <td>{batch.invalid > 0 && <button type="button" disabled={busy} onClick={() => openReview(batch)}>查看异常</button>}
                {batch.status === "committed" && <button type="button" disabled={busy}
                onClick={() => setUndoing(batch)}>撤销批次</button>}
                {batch.revertedAt && <span>{new Date(batch.revertedAt).toLocaleString("zh-CN")}</span>}
              </td>
            </tr>)}
          </tbody>
        </table>
      </div>
      {(batchPage > 0 || batches?.length === pageSize) && <div className="sheet-pager">
        <button type="button" disabled={busy || batchPage === 0} onClick={() => {
          setUndoing(undefined); setBatchPage(batchPage - 1);
        }}>上一页</button>
        <span>第 {batchPage + 1} 页</span>
        <button type="button" disabled={busy || batches?.length !== pageSize} onClick={() => {
          setUndoing(undefined); setBatchPage(batchPage + 1);
        }}>下一页</button>
      </div>}
    </section>}

    {view === "export" && <section className="panel archive-panel" aria-label="导出档案">
      <div className="sheet-panel-head">
        <div><h2>导出档案</h2><p>按编号或名称筛选。导出文件不含身份证和联系电话。</p></div>
        <button type="button" className="archive-primary" disabled={busy || !columns.length} onClick={download}>下载 XLSX</button>
      </div>
      <div className="sheet-form">
        {targetControl}
        <label>编号或名称<input value={query} onChange={e => setQuery(e.target.value)} maxLength={100}
          disabled={busy} placeholder="留空导出全部" /></label>
      </div>
      <fieldset className="sheet-export-columns">
        <legend>导出列</legend>
        <div className="sheet-form">
          {fields.filter(field => field.exportable).map(field => <label className="archive-check" key={field.key}>
            <input type="checkbox" checked={columns.includes(field.key)} disabled={busy} onChange={e => {
              if (e.target.checked) setColumns([...columns, field.key]);
              else setColumns(columns.filter(value => value !== field.key));
            }} />{field.label}
          </label>)}
        </div>
      </fieldset>
    </section>}
  </div>;
}
