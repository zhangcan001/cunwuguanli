
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { SheetDialog } from "../components";
import { useEditGuard, useEditProtection } from "../EditProtection";
import { Link } from "react-router-dom";
import { RecordHeading } from "../Workbench";
import { deskRecordName } from "./DeskLists";
import { ArchiveFiles } from "../archives/ArchiveFiles";
import { errorText } from "../archives/model";
import type { Category, Field, Related, Row, Tab } from "./model";
import { display } from "./model";

export { SheetDialog } from "../components";

type Option = { id: string; code: string; label: string };

function Reference({ table, field, value, label, onChange, disabled }: {
  table: string; field: Field; value: string; label: string;
  onChange: (value: string, label: string) => void; disabled: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [options, setOptions] = useState<Option[]>();
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    let active = true;
    setOptions(undefined);
    setError("");
    const timer = window.setTimeout(() => {
      invoke<Option[]>("specialty_options", { table, field: field.key, query })
        .then(data => { if (active) setOptions(data); })
        .catch((e: unknown) => { if (active) setError(errorText(e)); });
    }, query ? 160 : 0);
    return () => { active = false; window.clearTimeout(timer); };
  }, [open, table, field.key, query]);

  return <fieldset className="special-reference">
    <legend>{field.label}{field.required && <span className="special-required"> *</span>}</legend>
    <div className="special-link-selection">
      <span>{label || (value ? "已关联" : "未关联")}</span>
      <button type="button" aria-expanded={open} disabled={disabled}
        onClick={() => setOpen(o => !o)}>{open ? "收起" + field.label : "选择" + field.label}</button>
      {value && !field.required && <button type="button" disabled={disabled}
        onClick={() => onChange("", "")}>清除{field.label}</button>}
    </div>
    {open && <div className="special-reference-options">
      <label>搜索{field.label}<input value={query} onChange={e => setQuery(e.target.value)}
        placeholder="名称或编号" maxLength={100} disabled={disabled} /></label>
      <label>匹配的{field.label}<select value="" disabled={disabled || !options?.length} onChange={e => {
        const picked = options?.find(item => item.id === e.target.value);
        if (picked) { onChange(picked.id, picked.label); setOpen(false); }
      }}>
        <option value="">{options ? options.length ? "从下列结果选择" : "没有匹配记录" : "正在查找…"}</option>
        {options?.map(opt => <option key={opt.id} value={opt.id}>{opt.label} · {opt.code}</option>)}
      </select></label>
      {error && <p role="alert" className="archive-error">{error}</p>}
    </div>}
  </fieldset>;
}

function RecordForm({ tab, row, related, categories, busy, publicDraft, onSave }: {
  tab: Tab; row?: Row; related?: Related; categories: Category[]; busy: boolean; publicDraft: boolean;
  onSave: (values: Record<string, string>, leaving: boolean) => Promise<boolean>;
}) {
  const seed = related && !row ? { [related.field]: related.id } : {};
  const [values, setValues] = useState<Record<string, string>>(row?.values ?? seed);
  const [labels, setLabels] = useState<Record<string, string>>(row?.labels ?? (related ? { [related.field]: related.label } : {}));
  const form = useRef<HTMLFormElement>(null);
  const base = row?.values ?? seed;
  const dirty = Object.entries(values).some(([key,value]) => value !== (base[key] ?? ""));
  const save = (leaving: boolean) => onSave(publicDraft ? { ...values, status: "draft", public_date: "" } : values, leaving);
  useEditProtection(!tab.key.startsWith("election_") && !tab.key.startsWith("voter_") && dirty,
    busy, async () => !!form.current?.reportValidity() && await save(true));
  function submit(e: FormEvent) {
    e.preventDefault();
    void save(false);
  }
  return <form ref={form} onSubmit={submit}>
    {publicDraft && <p className="special-muted">只带入来源会议。请另填可公开内容，保存只生成本机草稿，不会发布。</p>}
    {tab.fields.some(field => field.private) && <p className="special-muted special-private">
      办理说明只填写此项村级业务所需信息。
    </p>}
    <div className="special-form-grid">
      {tab.fields.map(field => {
        const value = values[field.key] ?? "";
        const required = field.required && !(tab.key === "engineering_projects"
          && field.key === "budget_cents" && row && !row.values.budget_cents);
        const update = (next: string) => setValues(prev => ({ ...prev, [field.key]: next }));
        if (publicDraft && field.key === "meeting_id") return <div key={field.key}>
          <strong>来源会议</strong><p>{labels[field.key]}</p>
        </div>;
        if (publicDraft && (field.key === "status" || field.key === "public_date")) return null;
        if (row && field.fixed) return <div key={field.key}><strong>{field.label}</strong><p>{display(row, field)}</p></div>;
        if (field.kind === "link") {
          return <Reference key={field.key} table={tab.key} field={field} value={value}
            label={labels[field.key] ?? ""} disabled={busy} onChange={(id, label) => {
              update(id);
              setLabels(prev => ({ ...prev, [field.key]: label }));
            }} />;
        }
        let choices = field.choices;
        if (field.kind === "category") {
          choices = categories.filter(group => group.enabled || group.code === value)
            .map(group => [group.code, group.name + (group.enabled ? "" : "（已停用）")]);
        }
        if (value && !choices.some(([key]) => key === value)) choices = [...choices, [value, labels[field.key] || value]];
        const control = field.kind === "notes"
          ? <textarea value={value} onChange={e => update(e.target.value)} maxLength={field.private ? 500 : 2000}
            rows={3} disabled={busy} required={required} />
          : field.kind === "select" || field.kind === "category"
          ? <select value={value} onChange={e => update(e.target.value)} disabled={busy} required={required}>
              <option value="">请选择</option>{choices.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
            </select>
          : <input value={value} onChange={e => update(e.target.value)} disabled={busy} required={required}
              type={field.kind === "date" ? "date" : "text"} maxLength={field.kind === "measure" ? 14 : field.kind === "money" ? 13 : 200}
              inputMode={field.kind === "money" || field.kind === "measure" ? "decimal" : ["year", "month"].includes(field.kind) ? "numeric" : undefined}
              placeholder={field.kind === "measure" ? "如 123.456" : field.kind === "money" ? "如 123.45" : undefined} />;
        return <label key={field.key} className={field.kind === "notes" ? "special-wide" : undefined}>
          <span>{field.label}{required && <span className="special-required"> *</span>}</span>{control}
        </label>;
      })}
    </div>
    <div className="special-dialog-actions"><button className="archive-primary" disabled={busy}>{publicDraft ? "保存公开草稿" : row?.archived ? "确认恢复记录" : "保存记录"}</button></div>
  </form>;
}

export type PrintSheet = { title: string; columns: string[]; rows: string[][] };

export function RecordPanel({ tab, row, newRecord, publicDraft, desk = false, related, allTabs, categories, close, onSaved, onRelated, onPrint, onOpenLinked, onBackToRecord }: {
  tab: Tab; row?: Row; newRecord: boolean; publicDraft: boolean; desk?: boolean; related?: Related; allTabs: Tab[]; categories: Category[];
  close: () => void; onSaved: (id?: string) => void; onRelated: (tab: Tab, related: Related, draft?: boolean) => void;
  onPrint: (data: PrintSheet) => void;
  onOpenLinked?: (tab: Tab, id: string) => Promise<void>;
  onBackToRecord?: () => Promise<void>;
}) {
  const projects = tab.key === "engineering_projects";
  const [mode, setMode] = useState(newRecord ? "edit" : "view");
  const editGuard = useEditGuard();
  const leave = (action: () => void) => editGuard ? editGuard.leave(action) : action();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function run(action: () => Promise<void>) {
    setError(""); setBusy(true);
    try { await action(); return true; }
    catch (e) { setError(errorText(e)); return false; }
    finally { setBusy(false); }
  }

  if (projects && !newRecord && row) {
    const amount = tab.fields.find(field => field.key === "budget_cents");
    return <section className="workbench-record-detail desk-project-detail" aria-labelledby="project-details-title">
      <RecordHeading id="project-details-title" path="集体事务 / 村级工程项目"
        title={row.values.name} focus={mode === "view"}
        status={<span className="workbench-status" data-status={row.archived ? "archived" : "active"}>{row.archived ? "已停用" : "有效档案"}</span>}
        facts={[["项目金额（元）", amount ? display(row, amount) : "—"]]}
        actions={<>
          <button type="button" disabled={busy} onClick={() => leave(close)}>返回项目列表</button>
          {mode === "view" && !row.archived && <button type="button" disabled={busy} onClick={() => setMode("edit")}>编辑记录</button>}
          {mode === "view" && row.archived && tab.restorable && <button type="button" className="archive-primary"
            disabled={busy} onClick={() => setMode("edit")}>恢复记录</button>}
          {mode === "view" && !row.archived && <details className="family-manage">
            <summary>更多操作</summary>
            <div><button type="button" disabled={busy} onClick={() => setMode("archive")}>停用档案</button></div>
          </details>}
        </>} />
      {error && <p className="special-alert" role="alert">{error}</p>}
      {mode === "archive" && <div className="special-warning" role="group" aria-label="确认归档">
        <p>停用不删除资料，仍可在「已停用档案」中查看和取回。</p>
        <div className="special-dialog-actions">
          <button type="button" disabled={busy} onClick={() => setMode("view")}>取消</button>
          <button type="button" disabled={busy} onClick={() => void run(async () => {
            await invoke("specialty_archive", { table: tab.key, record: row.id, revision: row.revision });
            onSaved();
          })}>确认停用</button>
        </div>
      </div>}
      {mode === "edit" ? <section className="panel archive-panel" aria-label={row.archived ? "恢复项目档案" : "编辑项目档案"}>
        <h2>{row.archived ? "恢复项目档案" : "编辑项目档案"}</h2>
        <RecordForm tab={tab} row={row} categories={categories} busy={busy} publicDraft={false}
          onSave={(values,leaving) => run(async () => {
            await invoke<string>(row.archived ? "specialty_restore" : "specialty_save", {
              table: tab.key, row: [row.id, row.revision],
              values: { name: values.name ?? "", budget_cents: values.budget_cents ?? "" },
            });
            if (!leaving) onSaved(row.id);
          })} />
        <button type="button" disabled={busy} onClick={() => leave(close)}>取消编辑</button>
      </section> : <ArchiveFiles kind={tab.key} owner={row.id} readOnly={row.archived} archiveSet />}
    </section>;
  }

  const publicTab = tab.key === "meeting_records" ? allTabs.find(item => item.key === "public_records") : undefined;
  const newPublicDraft = row && !row.archived && publicTab && <button type="button"
    className="archive-primary" disabled={busy}
    onClick={() => onRelated(publicTab, { field: "meeting_id", id: row.id, label: row.values.name }, true)}>
    新建公开草稿
  </button>;
  const relatedActions = row && [
    ...(tab.key === "collection_projects" ? allTabs.filter(item => item.key === "collection_records").map(next =>
      <button type="button" key="outstanding" disabled={busy} onClick={() =>
        onRelated(next, { field: "project_id", id: row.id, label: "所选收缴项目", outstanding: true })}>查看欠缴名单</button>) : []),
    ...allTabs.flatMap(next => next.key === tab.key ? [] : next.fields.filter(field => field.target === tab.key).map(field =>
      <button type="button" key={next.key + field.key} disabled={busy} onClick={() => onRelated(next, {
        field: field.key, id: row.id, label: "所选" + tab.label,
      })}>查看{next.label}</button>)),
  ];
  return <SheetDialog title={publicDraft ? "新建公开草稿" : mode === "edit" ? (row?.archived ? "恢复" : row ? "编辑" : "新增") + tab.label : tab.label + "详情"}
    close={() => { if (!busy) leave(close); }} className={"special-drawer" + (desk ? " desk-record-drawer" : "")}>
    {error && <p className="special-alert" role="alert">{error}</p>}
    {mode === "edit" && <>
      {tab.fields.some(field => field.kind === "category") && !categories.some(group => group.enabled) &&
        <p className="special-muted">可在民政对象页面的「管理类别」添加启用的类别。</p>}
      <RecordForm tab={tab} row={row} related={related} categories={categories}
        busy={busy} publicDraft={publicDraft} onSave={(values,leaving) => run(async () => {
          const id = await invoke<string>(row?.archived ? "specialty_restore" : "specialty_save", {
            table: tab.key, row: row ? [row.id, row.revision] : null,
            values: projects ? { name: values.name ?? "", budget_cents: values.budget_cents ?? "" } : values,
          });
          if (!leaving) onSaved(projects && newRecord ? id : undefined);
        })} />
      {row && <button type="button" disabled={busy} onClick={() => leave(close)}>取消编辑</button>}
    </>}
    {mode !== "edit" && row && <>
      {desk && <div className="desk-drawer-record">
        <h3>{deskRecordName(tab, row)}</h3>
        {tab.status && row.values[tab.status.key] && <span className={"special-pill " + row.values[tab.status.key]}>{display(row, tab.status)}</span>}
        {row.archived && <span className="special-pill">已归档</span>}
        {onBackToRecord && mode === "view" && <button type="button" className="desk-inline-reference"
          disabled={busy} onClick={() => void run(onBackToRecord)}>返回上条记录</button>}
      </div>}
      {desk && (!!relatedActions?.length || newPublicDraft) && <section className="desk-related-actions" aria-label="关联业务">
        <h3>关联业务</h3><div className="workbench-actions">{newPublicDraft}{relatedActions}</div>
        {newPublicDraft && <p className="desk-related-notice">只带入来源会议，不复制会议内容，也不会自动公开。</p>}
      </section>}
      {desk && <h3 className="desk-drawer-subtitle">记录信息</h3>}
      <dl className="special-detail">
        {tab.fields.map(field => {
          const id = row.values[field.key];
          const linked = onOpenLinked && id && field.kind === "link" && allTabs.find(other => other.key === field.target);
          return <div key={field.key} className={field.kind === "notes" ? "special-wide" : undefined}>
            <dt>{field.label}</dt>
            <dd>{id && (field.target === "residents" || field.target === "households")
              ? <Link to={"/" + field.target + "?record=" + id} onClick={close}>{display(row, field)}</Link>
              : linked && id !== row.id && mode === "view"
              ? <button className="desk-inline-reference" type="button" disabled={busy}
                onClick={() => void run(() => onOpenLinked(linked, id))}>{display(row, field)}</button>
              : display(row, field)}</dd>
          </div>;
        })}
        {!desk && <div className="special-wide"><dt>记录编号</dt><dd className="special-id">{row.id}</dd></div>}
      </dl>
      {desk && <details className="desk-system-id"><summary>内部记录编号</summary><p className="special-id">{row.id}</p></details>}
      {tab.attachment && <ArchiveFiles kind={tab.key} owner={row.id} readOnly={row.archived} />}
      {tab.key === "public_records" && row.values.status === "draft" &&
        <p className="special-muted">草稿尚未确认，不能作为公开材料打印。</p>}
      {(!row.archived || tab.restorable || (tab.print && tab.printArchived)) && <div className="special-dialog-actions">
        {row.archived && tab.restorable && <button type="button" className="archive-primary" disabled={busy}
          onClick={() => setMode("edit")}>恢复记录</button>}
        {!desk && newPublicDraft}
        {!row.archived && tab.editable && <button type="button" className="archive-primary" disabled={busy}
          onClick={() => setMode("edit")}>编辑记录</button>}
        {tab.print && (tab.key !== "public_records" || row.values.status !== "draft")
          && (!row.archived || tab.printArchived) && <button type="button" disabled={busy} onClick={() => void run(async () => {
          const preview = await invoke<PrintSheet>("specialty_print_preview", { table: tab.key, record: row.id });
          onPrint(preview);
        })}>{tab.print}</button>}
        {!row.archived && <button type="button" disabled={busy} onClick={() => setMode("archive")}>归档记录</button>}
      </div>}
      {mode === "archive" && <div className="special-warning" role="group" aria-label="确认归档">
        <p>归档后可在「已归档」列表查阅。有关联的有效记录时，系统会提示先处理关联。</p>
        <div className="special-dialog-actions"><button type="button" disabled={busy} onClick={() => setMode("view")}>取消</button>
          <button type="button" disabled={busy} onClick={() => void run(async () => {
            await invoke("specialty_archive", { table: tab.key, record: row.id, revision: row.revision });
            onSaved();
          })}>确认归档</button></div>
      </div>}
      {!desk && !!relatedActions?.length && <div className="special-dialog-actions">{relatedActions}</div>}
    </>}
  </SheetDialog>;
}

export function CategoriesPanel({ categories, update, close }: {
  categories: Category[]; update: (data: Category[]) => void; close: () => void;
}) {
  const [edit, setEdit] = useState<Category>({ code: "", name: "", enabled: true });
  const [lockedCode, setLockedCode] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  function reset() { setLockedCode(false); setEdit({ code: "", name: "", enabled: true }); setError(""); setSaved(false); }
  async function save(e: FormEvent) {
    e.preventDefault(); setBusy(true); setError(""); setSaved(false);
    try {
      update(await invoke<Category[]>("specialty_category_save", edit));
      reset(); setSaved(true);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }
  return <SheetDialog title="管理民政类别" close={() => { if (!busy) close(); }} className="special-drawer">
    <form onSubmit={e => void save(e)}>
      <div className="special-form-grid">
        <label>稳定代码<input value={edit.code} maxLength={40} required readOnly={lockedCode} disabled={busy}
          onChange={e => setEdit({ ...edit, code: e.target.value })} /></label>
        <label>类别名称<input value={edit.name} maxLength={80} required disabled={busy}
          onChange={e => setEdit({ ...edit, name: e.target.value })} /></label>
        <label className="archive-check"><input type="checkbox" checked={edit.enabled} disabled={busy}
          onChange={e => setEdit({ ...edit, enabled: e.target.checked })} />启用类别</label>
      </div>
      <div className="special-dialog-actions"><button className="archive-primary" disabled={busy}>保存类别</button>
        {lockedCode && <button type="button" disabled={busy} onClick={reset}>新建类别</button>}</div>
    </form>
    {error && <p role="alert" className="special-alert">{error}</p>}
    {saved && <p role="status">类别已保存。</p>}
    <div className="archive-table"><table aria-label="民政类别">
      <thead><tr><th>代码</th><th>名称</th><th>状态</th><th>操作</th></tr></thead>
      <tbody>{categories.map(item => <tr key={item.code}>
        <td>{item.code}</td><td>{item.name}</td><td>{item.enabled ? "已启用" : "已停用"}</td>
        <td><button type="button" disabled={busy} onClick={() => {
          setEdit(item); setLockedCode(true); setSaved(false);
        }}>编辑{item.name}</button></td></tr>)}</tbody>
    </table></div>
  </SheetDialog>;
}
