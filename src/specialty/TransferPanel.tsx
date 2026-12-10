
import { Channel, invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { errorText } from "../archives/model";
import { encodeFile, saveLocalCopy } from "../localFiles";
import type { Tab } from "./model";
import { pageSize } from "./model";
import { SheetDialog } from "./RecordPanel";
import { HeaderSelection, type DetectedHeaders, type HeaderRange } from "../spreadsheets/HeaderSelection";

const workbookMime = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const outcomes = { insert: "新增", update: "更新", unchanged: "无变化", invalid: "异常" };
type Line = { row: number; status: keyof typeof outcomes; message: string };
type Preview = { rows: Line[]; inserted: number; updated: number; unchanged: number; invalid: number; token: string | null };
type Batch = { id: string; name: string; sheet: string; status: string; inserted: number; updated: number; finishedAt: string; invalid: number };
type Template = { name: string; headers: string[]; mapping: Record<string, number> };
type Progress = { stage: "read" | "check" | "write"; complete: number; total: number };

export function TransferPanel({ tab, focusBatch, collective, close, onChange }: { tab: Tab; focusBatch?: string|null; collective: boolean; close: () => void; onChange: () => void }) {
  const [file, setFile] = useState<{ name: string; data: string; sheets: string[] }>();
  const [sheet, setSheet] = useState("");
  const [detected, setDetected] = useState<DetectedHeaders>();
  const [headerRange, setHeaderRange] = useState<HeaderRange>();
  const [mapping, setMapping] = useState<Record<string, number>>({});
  const [templates, setTemplates] = useState<Template[]>([]);
  const [templateName, setTemplateName] = useState("");
  const [preview, setPreview] = useState<Preview>();
  const [validOnly,setValidOnly]=useState(false);
  const [includeOriginal,setIncludeOriginal]=useState(false);
  const [page, setPage] = useState(0);
  const [onlyInvalid, setOnlyInvalid] = useState(false);
  const [batches, setBatches] = useState<Batch[]>([]);
  const [batchPage, setBatchPage] = useState(0);
  const [selectedBatch,setSelectedBatch]=useState(focusBatch??null);
  const [revision, setRevision] = useState(0);
  const [undoing, setUndoing] = useState<Batch>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [progress, setProgress] = useState<Progress>();
  const job = useRef<string | null>(null);
  const request = file && detected && !detected.needsHeaderConfirmation &&
    { table: tab.key, name: file.name, data: file.data, sheet, headerRange, mapping };

  useEffect(() => {
    let active = true;
    invoke<Batch[]>("specialty_import_batches", { table: tab.key, offset: batchPage * pageSize, batch:selectedBatch })
      .then(rows => { if (active) setBatches(rows); })
      .catch((e: unknown) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [tab.key, batchPage, revision, selectedBatch]);

  useEffect(() => () => {
    if (job.current) void invoke("spreadsheet_cancel", { jobId: job.current }).catch(() => undefined);
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true); setError(""); setMessage("");
    try { await action(); }
    catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  async function importJob<T>(command: string, args: Record<string, unknown>) {
    const jobId = crypto.randomUUID();
    job.current = jobId;
    const channel = new Channel<Progress>();
    channel.onmessage = event => { if (job.current === jobId) setProgress(event); };
    setProgress({ stage: "read", complete: 0, total: 0 });
    try { return await invoke<T>(command, { ...args, jobId, progress: channel }); }
    finally { job.current = null; setProgress(undefined); }
  }

  function cancel() {
    const jobId = job.current;
    if (jobId) void invoke("spreadsheet_cancel", { jobId }).catch(e => setError(errorText(e)));
  }

  async function analyze(source: NonNullable<typeof file>, selected: string, range?: HeaderRange) {
    setSheet(selected); setHeaderRange(range); setPreview(undefined); setDetected(undefined);
    setIncludeOriginal(false); setValidOnly(false);
    const result = await invoke<DetectedHeaders>("specialty_import_headers", {
      table: tab.key, name: source.name, data: source.data, sheet: selected, headerRange: range,
    });
    setDetected(result); setMapping(result.mapping);
    setTemplates(await invoke<Template[]>("specialty_import_templates", { table: tab.key }));
  }

  function choose(selected: File) {
    setPreview(undefined); setFile(undefined); setSheet(""); setDetected(undefined);
    void run(async () => {
      if (selected.size > 8 * 1024 * 1024) throw "单个文件上限为 8 MiB。";
      const data = await encodeFile(selected);
      const sheets = await invoke<string[]>("specialty_import_sheets", { name: selected.name, data });
      const source = { name: selected.name, data, sheets };
      setFile(source);
      await analyze(source, sheets[0]);
    });
  }

  function check() {
    if (!request) return;
    setPreview(undefined); setPage(0); setOnlyInvalid(false);
    void run(async () => {
      setPreview(await importJob<Preview>("specialty_import_preview", { request, validOnly }));
    });
  }

  function commit() {
    if (!request || !preview?.token) return;
    const {token,invalid}=preview;
    setPreview(undefined);
    void run(async () => {
      await importJob<string>("specialty_import_commit", { request, token, validOnly });
      setFile(undefined); setSheet(""); setBatchPage(0);
      setRevision(value => value + 1);
      setMessage(invalid ? "部分完成：合格记录已写入，" + invalid + " 条未纳入。" : "批次已导入。");
      onChange();
    });
  }

  const relevantTemplates = detected ? templates.filter(template => template.headers.length === detected.headers.length &&
    template.headers.every((value, index) => value === detected.headers[index])) : [];
  const lines = preview?.rows.filter(row => !onlyInvalid || row.status === "invalid") ?? [];
  const pageCount = Math.max(1, Math.ceil(lines.length / pageSize));
  return <SheetDialog title={tab.label + "批量导入"} close={() => { if (!busy) close(); }} className="special-drawer">
    <p className="special-muted">支持自动识别 XLSX、XLS 或 UTF-8 CSV 表头，可手动修正。新增时留空记录编号。更新使用本栏目导出的记录编号，空白字段保留原值。</p>
    <p className="special-muted">关联列填写对应档案或业务编号。没有业务编号的关联栏目使用导出的记录编号。</p>
    {["party_profiles", "voter_registrations", "women_org_members"].includes(tab.key) &&
      <p className="special-muted">已有村民档案可用文本身份证号关联；姓名只用于核对，不会按姓名建档。档案编号与身份证同时填写时必须对应同一人。</p>}
    {tab.key === "collective_fund_records" &&
      <p className="special-muted">同一凭证需再增一分录时，在「分录处理」填写「新分录」；更正已有分录请使用本栏导出的原记录编号。可用「票面金额（元）」登记或更正该凭证票面，同一凭证在文件中的票面须一致。</p>}
    {!tab.editable && <p className="special-muted">更正已建立的合同关联时，请先归档旧关联，再导入新关联。</p>}
    <div className="special-dialog-actions"><button type="button" disabled={busy} onClick={() => void run(async () => {
      const data = await invoke<string>("specialty_template", { table: tab.key });
      saveLocalCopy(tab.label + "导入模板.xlsx", data, workbookMime);
    })}>下载导入模板</button></div>
    <div className="special-form-grid">
      <label>{collective ? "集体事务源表格" : "专项源表格"}<input type="file" accept=".xlsx,.xls,.csv" disabled={busy} onChange={e => {
        const picked = e.target.files?.[0]; e.target.value = "";
        if (picked) choose(picked);
      }} /></label>
      {file && <label>工作表<select value={sheet} disabled={busy} onChange={e => {
        void run(() => analyze(file, e.target.value));
      }}>{file.sheets.map(name => <option key={name}>{name}</option>)}</select></label>}
    </div>
    {file && <p className="special-muted">{file.name}</p>}
    {file && detected && <>
      <HeaderSelection result={detected} busy={busy} key={sheet + ":" + detected.header.start + ":" + detected.header.end + ":" + !!headerRange}
        onApply={range => void run(() => analyze(file, sheet, range))} />
      <details>
        <summary>核对字段映射</summary>
        {relevantTemplates.length > 0 && <label>已有专项模板<select value="" disabled={busy || !request} onChange={event => {
          const selected = relevantTemplates.find(template => template.name === event.target.value);
          if (selected) { setMapping(selected.mapping); setPreview(undefined); }
        }}>
          <option value="">选择匹配当前表头的模板</option>
          {relevantTemplates.map(template => <option key={template.name}>{template.name}</option>)}
        </select></label>}
        <div className="special-form-grid">
          {detected.fields.map(([key, label]) => <label key={key}>{label}
            <select disabled={busy} value={mapping[key] ?? ""} onChange={e => {
              const next = { ...mapping }; const value = e.target.value;
              if (value === "") delete next[key]; else next[key] = Number(value);
              setMapping(next); setPreview(undefined);
            }}>
              <option value="">跳过此字段</option>
              {detected.headers.map((value, index) => <option key={index} value={index}
                disabled={Object.entries(mapping).some(([field, column]) => field !== key && column === index)}>
                {index + 1} 列 · {value || "空白表头"}{detected.suggestions?.[key]?.includes(index) ? "（可能对应，须手动选择）" : ""}
              </option>)}
            </select>
          </label>)}
        </div>
        <div className="archive-tools">
          <label>专项模板名称<input value={templateName} maxLength={60} disabled={busy}
            onChange={event => setTemplateName(event.target.value)} /></label>
          <button type="button" disabled={busy || !request || !templateName.trim()} onClick={() => void run(async () => {
            await invoke("specialty_save_import_template", { request, name: templateName });
            setTemplateName(""); setMessage("专项映射模板已保存。");
            setTemplates(await invoke<Template[]>("specialty_import_templates", { table: tab.key }));
          })}>保存专项映射模板</button>
        </div>
      </details>
    </>}
    <div className="special-dialog-actions"><button className="archive-primary" type="button" disabled={busy || !request} onClick={check}>
      {collective ? "生成导入预览" : "生成专项预览"}
    </button></div>
    {request && <label className="archive-check"><input type="checkbox" checked={validOnly} disabled={busy}
      onChange={event => { setValidOnly(event.target.checked); setPreview(undefined); }} />仅提交可独立通过的数据（切换后重新预览）</label>}
    {busy && progress && <div className="special-warning special-job">
      <label>{ { read: "正在读取工作表", check: "正在核对数据", write: "正在写入记录" }[progress.stage] }
        <progress value={progress.total ? progress.complete : undefined} max={progress.total || 1} />
      </label>
      <button type="button" onClick={cancel}>取消表格任务</button>
    </div>}
    {error && <p role="alert" className="special-alert">{error}</p>}
    {message && <p role="status">{message}</p>}
    {preview && <section className="special-transfer-section">
      <h3>导入核对</h3>
      <p>新增 {preview.inserted} · 更新 {preview.updated} · 无变化 {preview.unchanged} · 异常 {preview.invalid}</p>
      {preview.invalid > 0 && <><p className="special-warning">请核对异常；无法安全拆分的关联、凭证明细或疑似重复需要整批修正。</p>
        <label className="archive-check"><input type="checkbox" checked={includeOriginal} disabled={busy}
          onChange={event => setIncludeOriginal(event.target.checked)} />包含原值，可能含个人或业务敏感信息</label>
        <button type="button" disabled={busy || !request} onClick={() => void run(async () => {
          const data=await invoke<string>("specialty_export_import_issues",{request,includeOriginal});
          saveLocalCopy("专项导入异常清单.xlsx",data,workbookMime);
        })}>导出异常清单 XLSX</button>
      </>}
      <label className="archive-check"><input type="checkbox" checked={onlyInvalid}
        onChange={e => { setOnlyInvalid(e.target.checked); setPage(0); }} />仅看异常</label>
      <div className="archive-table">
        <table aria-label={collective ? "导入预览" : "专项预览"}>
          <thead><tr><th>行号</th><th>结果</th><th>说明</th></tr></thead>
          <tbody>{lines.slice(page * pageSize, (page + 1) * pageSize).map(row =>
            <tr key={row.row}><td>{row.row}</td><td>{row.status === "invalid" && /^(已归档|疑似重复|数据冲突)：/.test(row.message) ? row.message.split("：",1)[0] : outcomes[row.status]}</td><td>{row.message}</td></tr>)}</tbody>
        </table>
      </div>
      {pageCount > 1 && <div className="special-dialog-actions">
        <button type="button" disabled={!page} onClick={() => setPage(n => n - 1)}>上一页</button>
        <span>第 {page + 1} / {pageCount} 页</span>
        <button type="button" disabled={page + 1 >= pageCount} onClick={() => setPage(n => n + 1)}>下一页</button>
      </div>}
      <div className="special-dialog-actions"><button className="archive-primary" type="button"
        disabled={busy || !preview.token} onClick={commit}>{collective ? "确认导入" : "确认专项导入"}</button></div>
    </section>}
    <section className="special-transfer-section">
      <h3>{collective ? "导入批次" : "专项批次"}</h3>
      {selectedBatch&&<button type="button" disabled={busy} onClick={()=>{setSelectedBatch(null);setBatchPage(0);}}>显示所有批次</button>}
      {undoing && <div className="special-warning" role="group" aria-label="确认撤销专项批次">
        <p>撤销 {undoing.name}？后续新增的修改或关联会阻止整批撤销。</p>
        <div className="special-dialog-actions">
          <button type="button" disabled={busy} onClick={() => setUndoing(undefined)}>取消</button>
          <button type="button" className="archive-primary" disabled={busy} onClick={() => void run(async () => {
            await invoke("specialty_import_undo", { table: tab.key, batch: undoing.id });
            setUndoing(undefined); setRevision(value => value + 1); setMessage(collective ? "批次已撤销。" : "专项批次已撤销。"); onChange();
          })}>确认撤销</button>
        </div>
      </div>}
      <div className="archive-table"><table aria-label={collective ? "导入批次" : "专项批次"}>
        <thead><tr><th>来源</th><th>时间</th><th>行数</th><th>状态</th><th>操作</th></tr></thead>
        <tbody>
          {!batches.length && <tr><td colSpan={5}>暂无批次记录。</td></tr>}
          {batches.map(batch => <tr key={batch.id}>
            <td>{batch.name}<br />{batch.sheet}</td><td>{new Date(batch.finishedAt).toLocaleString("zh-CN")}</td>
            <td>新增 {batch.inserted} · 更新 {batch.updated}{batch.invalid>0?" · 未纳入 "+batch.invalid:""}</td>
            <td>{batch.status === "reverted" ? "已撤销" : batch.invalid ? "部分完成" : "已提交"}</td>
            <td>{batch.status === "committed" && <button type="button" disabled={busy}
              onClick={() => setUndoing(batch)}>撤销批次</button>}</td>
          </tr>)}
        </tbody>
      </table></div>
      {(batchPage > 0 || batches.length === pageSize) && <div className="special-dialog-actions">
        <button type="button" disabled={!batchPage || busy} onClick={() => setBatchPage(value => value - 1)}>上一批</button>
        <button type="button" disabled={batches.length < pageSize || busy} onClick={() => setBatchPage(value => value + 1)}>下一批</button>
      </div>}
    </section>
  </SheetDialog>;
}
