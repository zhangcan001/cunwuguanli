
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import { createPortal } from "react-dom";
import { Link, useSearchParams } from "react-router-dom";
import { WorkbenchHeading } from "../Workbench";
import { DeskExtraColumns, DeskFilterLabels, DeskMetrics, DeskTabs, DeskToolbar, deskColumns, deskRecordName, deskSections, recordsWithLinkedNavigation } from "./DeskLists";
import { VoucherReview } from "./VoucherReview";
import { errorText } from "../archives/model";
import { saveLocalCopy } from "../localFiles";
import { systemPrint } from "../office/printing";
import type { PrintSource } from "../office/printing";
import { CategoriesPanel, RecordPanel, SheetDialog } from "./RecordPanel";
import type { PrintSheet } from "./RecordPanel";
import { TransferPanel } from "./TransferPanel";
import type { Category, Filter, Page, Related, Row, Tab } from "./model";
import { display, emptyFilter, optionLabel, pageSize } from "./model";
import "../archives/archives.css";
import "./specialty.css";
import "./desk-lists.css";

const descriptions: Record<string, string> = {
  "civil-affairs": "认定有效期、复核、帮扶补助及业务资料",
  party: "党员组织关系、党费、党建活动与参与记录",
  women: "成员任期、关爱服务、妇联活动与参与记录",
  voters: "选举届次、资格核实、登记、异议和名单",
  "family-health": "记录村级计生卫生服务及随访安排",
  collections: "年度项目、应缴实缴、欠缴和收据",
  land: "维护地块、承包流转与租赁合同及宅基地档案",
  collective: "按期间核对资金收支，维护资产、资源及合同关联",
  governance: "登记事件、走访、纠纷调解与回访，按需关联责任区域",
  projects: "项目结束后归档整套资料，按项目名称或金额查找",
  meetings: "管理会议信息、参会人员和村务公开材料",
};

function ListFilters({ tab, current, related, onApply, reset, compact, onOrigin, columnsMenu }: {
  tab: Tab; current: Filter; related: Related | undefined; onApply: (value: Filter) => void; reset: () => void;
  compact?: boolean; onOrigin?: () => void; columnsMenu?: ReactNode;
}) {
  const [values, setValues] = useState(current);
  const [advanced, setAdvanced] = useState(false);
  useEffect(() => { setValues(current); }, [current]);
  function submit(e: FormEvent) { e.preventDefault(); onApply(values); }
  const projects = tab.key === "engineering_projects";
  const funds = tab.key === "collective_fund_records";
  const searchLabel = projects ? "项目名称或金额" : "名称或编号";
  const dates = tab.date && <>
    <label className="special-date-filter">起始日期<input type="date" value={values.from}
      onChange={e => setValues(prev => ({ ...prev, from: e.target.value }))} /></label>
    <label className="special-date-filter">截止日期<input type="date" value={values.to}
      onChange={e => setValues(prev => ({ ...prev, to: e.target.value }))} /></label>
  </>;
  const scope = <label>记录范围<select value={values.archived ? "archived" : "active"}
    onChange={e => setValues(prev => ({ ...prev, archived: e.target.value === "archived" }))}>
    <option value="active">{projects ? "当前档案" : "有效"}</option><option value="archived">{projects ? "已停用档案" : "已归档"}</option>
  </select></label>;
  return <form className={"special-filters" + (tab.category ? " special-filters-classified" : "") + (compact ? " desk-business-filters" : "")} onSubmit={submit}>
    <label>{searchLabel}<input autoComplete="off" maxLength={100} value={values.query} placeholder={projects ? "如 排水工程 或 15950.08" : "输入名称或编号"}
      onChange={e => setValues(prev => ({ ...prev, query: e.target.value }))} /></label>
    {tab.category && <label>{tab.category.label}<input maxLength={200} value={values.category} placeholder="类别全称"
      onChange={e => setValues(prev => ({ ...prev, category: e.target.value }))} /></label>}
    {tab.status && <label>{tab.status.label}
      <select value={values.status} onChange={e => setValues(prev => ({ ...prev, status: e.target.value }))}>
        <option value="">全部</option>{tab.status.choices.map(([key, label]) => <option key={key} value={key}>{label}</option>)}
      </select></label>}
    {(!compact || funds) && dates}
    {!compact && scope}
    <div className="special-filter-actions">
      <button type="submit" className="archive-primary">查询</button>
      {compact && <button type="button" aria-expanded={advanced} aria-controls="desk-business-advanced"
        onClick={() => setAdvanced(open => !open)}>更多筛选</button>}
      <button type="button" onClick={reset}>重置</button>{columnsMenu}
    </div>
    {compact && <div className="desk-business-advanced" id="desk-business-advanced" hidden={!advanced}>
      {!funds && dates}{scope}
    </div>}
    {compact ? <DeskFilterLabels filter={current} tab={tab} onOrigin={onOrigin}
      relatedLabel={current.linked ? related?.label : undefined} /> : related && <p className="special-related">按{related.label}筛选。可重置为全部记录。</p>}
  </form>;
}

function Summary({ data, tab }: { data?: Page; tab: Tab }) {
  const groupTotal = data?.groups.reduce((sum, [, count]) => sum + count, 0) ?? 0;
  return <div className={"special-overview" + (groupTotal ? " special-overview-grouped" : "")}>
    <section className="special-kpis" aria-label="查询统计">
      <div><span>符合筛选</span><strong>{data ? data.total.toLocaleString("zh-CN") : "—"}</strong><small> 条</small></div>
      {data?.totals.map(([label, count]) => <div key={label}><span>{label}</span>
        <strong>{count}</strong></div>)}
    </section>
    {!!groupTotal && <section className="special-groups" aria-label="分类分布">
      <div className="special-group-bars">{data?.groups.slice(0, 6).map(([key, count]) => {
        const name = tab.status ? optionLabel(tab.status, key) : key;
        return <div key={key}>
          <div className="special-group-label"><span>{name}</span><strong>{count}</strong></div>
          <div className="special-track" aria-hidden="true"><div style={{ width: (100 * count / (data.total || 1)) + "%" }} /></div>
        </div>;
      })}</div>
    </section>}
  </div>;
}

function PrintPanel({ documentData, source, close }: { documentData: PrintSheet; source: PrintSource; close: () => void }) {
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState("");
  const [failed, setFailed] = useState(false);
  async function print() {
    setBusy(true);
    setOutcome("");
    try {
      await systemPrint(documentData.title, source);
      setFailed(false);
      setOutcome("已请求系统打印。");
    } catch (failure) {
      setFailed(true);
      setOutcome(errorText(failure));
    } finally { setBusy(false); }
  }
  return createPortal(<SheetDialog title="打印预览" close={() => { if (!busy) close(); }} className="special-print">
    <section className="special-print-content">
      <h2>{documentData.title}</h2>
      <p className="special-muted">共 {documentData.rows.length} 条</p>
      <div className="archive-table">
        <table aria-label={documentData.title}>
          <thead><tr>{documentData.columns.map(column => <th key={column} scope="col">{column}</th>)}</tr></thead>
          <tbody>{documentData.rows.map((row, i) => <tr key={i}>{row.map((cell, j) => <td key={j}>{cell || "—"}</td>)}</tr>)}</tbody>
        </table>
      </div>
    </section>
    <div className="special-dialog-actions"><button type="button" className="archive-primary"
      disabled={busy || !documentData.rows.length} onClick={() => void print()}>打印</button>
      {outcome && <p role={failed ? "alert" : "status"}>{outcome}</p>}</div>
  </SheetDialog>, document.body);
}

// Session-only; same approach as archiveViews. Remounts keep the last applied list state.
type ViewState = { key: string; filter: Filter; page: number; related?: Related; scroll: number };
const specialtyViews = new Map<string, ViewState>();

type Origin = { tab: Tab; id: string; filter: Filter; page: number; related?: Related };

export function SpecialtyPage({ module, title, collective }: { module: string; title: string; collective: boolean }) {
  const projects = module === "projects";
  const desk = !!deskSections[module];
  const linkedNavigation = recordsWithLinkedNavigation.has(module);
  const [params] = useSearchParams();
  const linkedTable=params.get("table");
  const linkedRecord=params.get("record");
  const sourceKind=params.get("newFrom");
  const sourceId=params.get("subject");
  const arrears=params.get("projectArrears");
  const importBatch=params.get("importBatch");
  const sourceUrl=(sourceKind==="residents"||sourceKind==="households")&&sourceId
    && /^[0-9a-f-]{36}$/.test(sourceId) ? "/" + sourceKind + "?record=" + sourceId : undefined;
  const recent = specialtyViews.get(module);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [key, setKey] = useState(recent?.key ?? "");
  const [filter, setFilter] = useState(recent?.filter ?? emptyFilter);
  const [page, setPage] = useState(recent?.page ?? 0);
  const [data, setData] = useState<Page>();
  const [related, setRelated] = useState<Related | undefined>(recent?.related);
  const [origins, setOrigins] = useState<Origin[]>([]);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [reviewVisited, setReviewVisited] = useState(false);
  const [extraColumns, setExtraColumns] = useState<Record<string, string[]>>({});
  const reviewTitle = useRef<HTMLHeadingElement>(null);
  const reviewButton = useRef<HTMLDivElement>(null);
  const [revision, refresh] = useState(0);
  const [categories, setCategories] = useState<Category[]>([]);
  const [drawer, setDrawer] = useState<"new" | "draft" | "detail" | "categories" | "transfer">();
  const [selected, setSelected] = useState<Row>();
  const [printing, setPrinting] = useState<PrintSheet>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const tab = tabs.find(item => item.key === key);
  const inlineProject = projects && drawer === "detail";
  const review = desk && key === "collective_fund_records" && reviewOpen;
  const columnSet = desk && tab ? deskColumns(tab) : undefined;
  const enabledExtra = extraColumns[key] ?? [];
  const columnsWithFilters = [
    "civil_affairs_cases", "governance_events", "visit_records", "party_profiles", "party_branches", "party_activities",
    "women_service_records", "women_org_members", "women_activities", "health_service_records", "meeting_records", "public_records",
  ].includes(key);
  const columnsMenu = !!columnSet?.extra.length && <DeskExtraColumns enabled={enabledExtra}
    extra={columnSet.extra} change={(field, show) => setExtraColumns(prev => ({
      ...prev, [key]: show ? [...(prev[key] ?? []), field] : (prev[key] ?? []).filter(item => item !== field),
    }))} />;
  const columns = columnSet ? [...columnSet.fields, ...columnSet.extra.filter(field => enabledExtra.includes(field.key))] : tab?.columns ?? [];
  const mainRef = useRef<HTMLDivElement>(null);
  const listScroll = useRef(recent?.scroll ?? 0);
  useLayoutEffect(() => {
    if (!key) return;
    specialtyViews.set(module, { key, filter, page, related, scroll: listScroll.current });
  }, [module, key, filter, page, related]);
  useLayoutEffect(() => {
    if (!projects) return;
    const main = mainRef.current?.closest("main");
    if (main) main.scrollTop = inlineProject ? 0 : listScroll.current;
  }, [projects, inlineProject, data]);
  useLayoutEffect(() => {
    if (!projects || inlineProject || !data) return;
    const main = mainRef.current?.closest("main");
    if (!main) return;
    const remember = () => {
      listScroll.current = main.scrollTop;
      if (key) specialtyViews.set(module, { key, filter, page, related, scroll: listScroll.current });
    };
    main.addEventListener("scroll", remember, { passive: true });
    return () => main.removeEventListener("scroll", remember);
  }, [projects, inlineProject, data, module, key, filter, page, related]);

  useLayoutEffect(() => {
    if (review) reviewTitle.current?.focus();
  }, [review]);

  useEffect(() => {
    let active = true;
    invoke<Tab[]>("specialty_tabs", { module }).then(result => {
      if (!active) return;
      setTabs(result);
      setKey(current => current && result.some(tab => tab.key === current) ? current : (result[0]?.key ?? ""));
    }).catch((e: unknown) => { if (active) setError(errorText(e)); });
    if (module === "civil-affairs") invoke<Category[]>("specialty_categories").then(rows => {
      if (active) setCategories(rows);
    }).catch((e: unknown) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [module]);

  useEffect(() => {
    if (!key) return;
    let active = true;
    setData(undefined); setError("");
    invoke<Page>("specialty_list", { table: key, filter, offset: page * pageSize }).then(result => {
      if (active) setData(result);
    }).catch((e: unknown) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [key, filter, page, revision]);

  useEffect(() => {
    if (!linkedTable || !linkedRecord || !tabs.some(item => item.key === linkedTable)) return;
    let active = true;
    setKey(linkedTable);
    invoke<Row>("specialty_detail", { table: linkedTable, record: linkedRecord }).then(row => {
      if(active){setReviewOpen(false);setSelected(row);setDrawer("detail");}
    }).catch((failure:unknown)=>{if(active)setError(errorText(failure));});
    return ()=>{active=false;};
  }, [linkedTable, linkedRecord, tabs]);

  useEffect(()=>{
    if(arrears && module==="collections" && /^[0-9a-f-]{36}$/.test(arrears) && tabs.some(t=>t.key==="collection_records")){
      const link={ field:"project_id",id:arrears,label:"指定收缴项目",outstanding:true };
      setKey("collection_records"); setPage(0);setRelated(link);setFilter({...emptyFilter,linked:[link.field,link.id],outstanding:true});
    }
  },[arrears,module,tabs]);

  useEffect(()=>{
    if(!sourceUrl || !linkedTable || !sourceId) return;
    const target=tabs.find(tab=>tab.key===linkedTable);
    const field=target?.fields.find(field=>field.target===sourceKind && field.kind==="link" &&
      (field.key==="resident_id" || field.key==="household_id"));
    if(!target||!field)return;
    let active=true;
    invoke<{name:string;number:string;status:string}>(sourceKind==="residents"?"resident_detail":"household_detail",{id:sourceId})
       .then(source=>{
          if(!active)return;
          if(source.status==="merged"){setError("已并户档案不能直接办理新业务。");return;}
          setKey(target.key); setSelected(undefined);
          setRelated({field:field.key,id:sourceId,label:source.name+" · "+source.number});
          setDrawer("new");
        }).catch(e=>{if(active)setError(errorText(e));});
    return ()=>{active=false;};
  },[sourceUrl,linkedTable,sourceId,sourceKind,tabs]);

  useEffect(()=>{
    if(!importBatch || !/^[0-9a-f-]{36}$/.test(importBatch) || !linkedTable ||
       !tabs.some(tab=>tab.key===linkedTable))return;
    setKey(linkedTable);
    setDrawer("transfer");
  },[importBatch,linkedTable,tabs]);

  function select(next: Tab, link?: Related, draft = false) {
    setReviewOpen(false);
    if (desk) {
      if (link && selected && tab) {
        setOrigins(previous => [...previous, { tab, id: selected.id, page, filter, related }]);
        link = { ...link, label: deskRecordName(tab, selected) };
      } else if (!link) setOrigins([]);
    }
    setDrawer(draft ? "draft" : undefined); setSelected(undefined); setMessage("");
    setKey(next.key); setPage(0); setRelated(link);
    setFilter({ ...emptyFilter, linked: link ? [link.field, link.id] : undefined, outstanding:link?.outstanding });
  }

  function reset() { setFilter({ ...emptyFilter }); setPage(0); setRelated(undefined); }
  async function loadOrigin() {
    const origin = origins[origins.length - 1];
    if (!origin) return;
    const row = await invoke<Row>("specialty_detail", { table: origin.tab.key, record: origin.id });
    setOrigins(previous => previous.slice(0, -1));
    setKey(origin.tab.key); setFilter(origin.filter); setPage(origin.page); setRelated(origin.related);
    setSelected(row); setDrawer("detail");
  }
  function returnToOrigin() { if (!busy) void perform(loadOrigin); }
  async function openLinked(next: Tab, id: string) {
    if (!tab || !selected) return;
    const row = await invoke<Row>("specialty_detail", { table: next.key, record: id });
    setOrigins(previous => [...previous, { tab, id: selected.id, filter, page, related }]);
    setKey(next.key); setFilter({ ...emptyFilter }); setPage(0); setRelated(undefined);
    setSelected(row); setDrawer("detail");
  }
  function newRecord() { setSelected(undefined); setDrawer("new"); }
  function closeReview() {
    setReviewOpen(false);
    requestAnimationFrame(() => reviewButton.current?.querySelector("button")?.focus());
  }
  const changed = () => { setPage(0); refresh(n => n + 1); };

  async function perform(action: () => Promise<void>) {
    setBusy(true); setError(""); setMessage("");
    try { await action(); }
    catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  function open(record: string) {
    if (!tab) return;
    if (projects && !inlineProject) listScroll.current = mainRef.current?.closest("main")?.scrollTop ?? 0;
    void perform(async () => {
      const row = await invoke<Row>("specialty_detail", { table: tab.key, record });
      setSelected(row); setDrawer("detail");
    });
  }

  function exportRows() {
    if (!tab) return;
    void perform(async () => {
      const file = await invoke<string>("specialty_export", { table: tab.key, filter });
      saveLocalCopy(tab.label + "导出.xlsx", file, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
      setMessage("已生成导出文件。");
    });
  }

  return <div ref={mainRef} className={"business archive specialty" + (projects || desk ? " workbench-page desk-sample" : "") + (desk ? " desk-business" : "")}>
    {desk ? <WorkbenchHeading section={deskSections[module]} title={title} description={descriptions[module]}
      actions={sourceUrl && <Link className="archive-import" to={sourceUrl}>返回来源档案</Link>} /> :
    projects ? (!inlineProject && <WorkbenchHeading section="集体事务" title={title}
      description={descriptions[module]}
      actions={!inlineProject && tab ? <button type="button" className="archive-primary" disabled={busy} onClick={() => {
        setSelected(undefined); setDrawer("new");
      }}>新建项目档案</button> : undefined} />) : <header className="special-header">
      <div><h1>{title}</h1><p>{descriptions[module]}</p>
        {sourceUrl&& <Link to={sourceUrl}>返回来源档案</Link>}</div>
      {tab && <div className="special-toolbar">
        {module === "civil-affairs" && <button type="button" disabled={busy} onClick={() => setDrawer("categories")}>管理类别</button>}
        {!projects && <button type="button" disabled={busy} onClick={() => setDrawer("transfer")}>批量导入</button>}
        {!projects && <button type="button" disabled={busy || !data} onClick={exportRows}>导出 XLSX</button>}
        <button type="button" className="archive-primary" disabled={busy} onClick={() => {
          setSelected(undefined); setDrawer("new");
        }}>{projects ? "新建项目档案" : "新增记录"}</button>
      </div>}
    </header>}
    {error && <p className="special-alert" role="alert">{error}</p>}
    {message && <p className="special-notice" role="status">{message}</p>}
    {!!tabs.length && !projects && (desk ?
      <DeskTabs tabs={tabs} active={key} title={title} busy={busy} onChoose={item => select(item)} /> :
      <div className="special-tabs" role="group" aria-label={title + "栏目"}>
        {tabs.map(item => <button key={item.key} type="button" aria-pressed={key === item.key}
          disabled={busy} onClick={() => select(item)}>{item.label}</button>)}
      </div>)}
    {tab && <>
      {!projects && !desk && <Summary data={data} tab={tab} />}
      {desk && tab.key === "collective_fund_records" && reviewVisited &&
        <div className="desk-review-host" hidden={!review}><VoucherReview onBack={closeReview} heading={reviewTitle} /></div>}
      {!inlineProject && <section hidden={review} className={"panel archive-panel special-list" + (projects || desk ? " workbench-list" : "")} aria-labelledby="special-list-title">
        {!projects && <header className="special-list-head">
          {desk ? <div className="desk-list-title"><h2 id="special-list-title">{tab.label}列表</h2>
            {data && <span className="special-muted">共 {data.total} 条</span>}</div> :
            <><h2 id="special-list-title">{tab.label}列表</h2>{data && <span className="special-muted">共 {data.total} 条</span>}</>}
          {desk && <div ref={reviewButton}><DeskToolbar onNew={newRecord} onImport={() => setDrawer("transfer")}
            onExport={exportRows} onCategories={module === "civil-affairs" ? () => setDrawer("categories") : undefined}
            onReview={tab.key === "collective_fund_records" ? () => { setMessage(""); setReviewVisited(true); setReviewOpen(true); } : undefined}
            busy={busy} exportReady={!!data} /></div>}
        </header>}
        {!desk && filter.outstanding&&<p className="special-muted">只显示该范围内仍有欠缴的记录。</p>}
        <ListFilters key={tab.key} tab={tab} current={filter} related={related} compact={desk}
          onOrigin={origins.length ? returnToOrigin : undefined} columnsMenu={columnsWithFilters ? columnsMenu : undefined}
          onApply={value => { setFilter({ ...value }); setPage(0); }} reset={reset} />
        {desk && ((data && (data.totals.length > 0 || data.groups.length > 1)) || (!columnsWithFilters && columnsMenu))
          ? <div className="desk-table-bar">
            {data && <DeskMetrics data={data} tab={tab} />}
            {!columnsWithFilters && columnsMenu}
          </div> : null}
        {projects && <header className="special-list-head"><h2 id="special-list-title">{tab.label}列表</h2>
          {data && <span className="special-muted">共 {data.total} 条</span>}</header>}
        <div className="archive-table">
          <table aria-label={tab.label + "列表"}>
            <thead><tr>{columns.map(field => <th key={field.key} scope="col">{field.label}</th>)}<th className={projects ? "special-project-action" : undefined} scope="col">操作</th></tr></thead>
            <tbody>
              {!data?.rows.length && <tr><td className="special-muted" colSpan={columns.length + 1}>
                {error ? "记录暂不可用。" : !data ? "正在读取记录…" : projects && !filter.query && !filter.archived
                  ? "暂无项目档案。可新建项目档案，再一次归档整套资料。" : "暂无符合条件的记录。"}
              </td></tr>}
              {data?.rows.map(row => <tr key={row.id}>
                {columns.map((field, index) => <td key={field.key} className={[
                  (desk && index === 0) || (projects && field.key === "name") ? "desk-project-name" : "",
                  field.kind === "money" || field.kind === "measure" ? "special-number" : "",
                  desk && field.kind === "date" ? "desk-date" : "",
                ].join(" ")}>
                  {field.key === tab.status?.key
                    ? <span className={"special-pill " + (row.values[field.key] || "")}>{display(row, field)}</span>
                    : display(row, field)}
                </td>)}
                <td><button type="button" disabled={busy} onClick={() => open(row.id)}>查看</button></td>
              </tr>)}
            </tbody>
          </table>
        </div>
        {data && (page > 0 || data.total > pageSize) && <div className="special-pager">
          <button type="button" disabled={page === 0 || busy} onClick={() => setPage(n => n - 1)}>上一页</button>
          <span>第 {page + 1} / {Math.max(1, Math.ceil(data.total / pageSize))} 页</span>
          <button type="button" disabled={(page + 1) * pageSize >= data.total || busy} onClick={() => setPage(n => n + 1)}>下一页</button>
        </div>}
      </section>}
      {(drawer === "new" || drawer === "draft" || drawer === "detail") && <RecordPanel
        key={tab.key + ":" + drawer + ":" + (selected?.id ?? "")}
        tab={tab} row={selected} newRecord={drawer !== "detail"} publicDraft={drawer === "draft"} desk={desk}
        related={related} allTabs={tabs} categories={categories}
        close={() => setDrawer(undefined)} onSaved={record => {
          setDrawer(undefined);
          if (projects && record) {
            // Keep the applied filter and page when returning from a project.
            refresh(n => n + 1);
            open(record);
          } else {
            setMessage(drawer === "draft" ? "公开草稿已保存，仅保存在本机。" : "记录已保存。");
            if (projects) refresh(n => n + 1); else changed();
          }
        }}
        onPrint={record => { setDrawer(undefined); setPrinting(record); }}
        onRelated={select} onOpenLinked={linkedNavigation ? openLinked : undefined}
        onBackToRecord={linkedNavigation && origins.length ? loadOrigin : undefined} />}
      {drawer === "categories" && <CategoriesPanel categories={categories} update={rows => {
        setCategories(rows); changed();
      }} close={() => setDrawer(undefined)} />}
      {drawer === "transfer" && <TransferPanel key={tab.key} tab={tab} focusBatch={linkedTable===tab.key?importBatch:undefined} collective={collective} onChange={changed} close={() => setDrawer(undefined)} />}
      {printing && <PrintPanel documentData={printing}
        source={tab.key === "election_batches" ? "voters" : tab.key === "collection_records" ? "receipt" :
          tab.key === "meeting_records" ? "meeting" : "public"}
        close={() => setPrinting(undefined)} />}
    </>}
  </div>;
}
