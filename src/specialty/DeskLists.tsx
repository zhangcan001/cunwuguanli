import type { MouseEvent } from "react";
import type { Field, Filter, Page, Row, Tab } from "./model";
import { display, optionLabel } from "./model";

export const deskSections: Record<string, string> = {
  "civil-affairs": "专项业务", collections: "专项业务", collective: "集体事务", governance: "集体事务",
  party: "专项业务", women: "专项业务", "family-health": "专项业务", land: "集体事务", meetings: "集体事务",
};

const auxiliaryTabs = new Set([
  "governance_event_updates", "mediation_participants", "mediation_actions", "governance_areas",
  "party_activity_members", "women_activity_members", "meeting_participants",
]);
export const recordsWithLinkedNavigation = new Set(["party", "women", "family-health", "land", "meetings"]);
const preferredColumns: Record<string, string[]> = {
  civil_affairs_cases: ["policy_name", "resident_id", "household_id", "case_category", "status", "valid_until"],
  collection_projects: ["name", "year", "subject_type", "standard_cents", "status", "end_date"],
  collection_records: ["project_id", "resident_id", "household_id", "due_cents", "paid_cents", "unpaid_cents", "payment_status", "receipt_no"],
  collective_fund_records: ["summary", "record_date", "direction", "category", "voucher_no", "amount_cents"],
  collective_assets: ["name", "asset_no", "asset_type", "original_value_cents", "status"],
  collective_resources: ["name", "resource_no", "resource_type", "area_milli_m2", "quantity_milli", "quantity_unit", "status"],
  collective_contracts: ["name", "contract_no", "counterparty", "amount_cents", "end_date", "status"],
  governance_events: ["title", "event_no", "event_type", "area_id", "event_date", "status"],
  visit_records: ["visit_date", "resident_id", "household_id", "visitor_resident_id"],
  mediation_cases: ["case_no", "case_type", "governance_event_id", "case_date", "follow_up_date", "status"],
  party_profiles: ["resident_id", "branch_id", "party_no", "status", "joined_date"],
  party_branches: ["name", "branch_no", "status"],
  party_activities: ["name", "activity_date", "activity_type"],
  women_org_members: ["resident_id", "position_code", "term_end", "status"],
  women_service_records: ["service_type", "resident_id", "household_id", "service_date", "status"],
  women_activities: ["name", "activity_date", "activity_type"],
  family_service_records: ["service_type", "resident_id", "household_id", "service_date", "status"],
  health_service_records: ["service_type", "resident_id", "next_visit_date", "status", "service_date"],
  land_parcels: ["name", "parcel_no", "location", "land_type", "area_milli_m2", "status"],
  land_contracts: ["contract_no", "parcel_id", "contract_type", "resident_id", "household_id", "end_date", "amount_cents", "status"],
  homestead_records: ["location", "homestead_no", "resident_id", "household_id", "area_milli_m2", "status"],
  meeting_records: ["name", "meeting_date", "meeting_type", "status", "meeting_no"],
  public_records: ["title", "status", "public_date", "category", "meeting_id"],
};
const recordNames: Record<string, string[]> = {
  civil_affairs_cases: ["policy_name", "resident_id", "household_id"],
  civil_affairs_reviews: ["result_code"],
  civil_affairs_support_records: ["support_type"],
  collection_projects: ["name", "year"],
  collection_records: ["project_id", "resident_id", "household_id"],
  collective_fund_records: ["summary"],
  governance_events: ["title", "event_no"],
  governance_event_updates: ["action_code"],
  visit_records: ["resident_id", "household_id", "visit_date"],
  mediation_cases: ["case_no", "case_type"],
  mediation_actions: ["action_type"],
  party_profiles: ["resident_id", "party_no"],
  party_fee_records: ["resident_id", "year", "month"],
  party_activity_members: ["activity_id", "resident_id"],
  women_org_members: ["resident_id", "position_code"],
  women_service_records: ["service_type", "resident_id", "household_id"],
  women_activity_members: ["activity_id", "resident_id"],
  family_service_records: ["service_type", "resident_id", "household_id"],
  health_service_records: ["service_type", "resident_id"],
  land_parcels: ["name", "parcel_no"],
  land_contracts: ["contract_no", "parcel_id"],
  homestead_records: ["location", "homestead_no"],
  meeting_records: ["name", "meeting_date"],
  meeting_participants: ["meeting_id", "resident_id"],
  public_records: ["title", "public_no"],
};

export function deskColumns(tab: Tab) {
  const order = preferredColumns[tab.key] ?? tab.columns.map(field => field.key);
  const fields = order.flatMap(key => tab.columns.filter(field => field.key === key));
  return { fields, extra: tab.columns.filter(field => !order.includes(field.key)) };
}

export function deskRecordName(tab: Tab, row: Row) {
  const keys = recordNames[tab.key] ?? ["name"];
  const values = keys.flatMap(key => {
    const field = tab.fields.find(field => field.key === key);
    return field && row.values[key] ? [display(row, field)] : [];
  });
  return values.length ? values.join(" · ") : tab.label;
}

export function DeskTabs({ tabs, active, title, busy, onChoose }: {
  tabs: Tab[]; active: string; title: string; busy: boolean; onChoose: (tab: Tab) => void;
}) {
  const button = (tab: Tab) => <button type="button" key={tab.key} aria-pressed={active === tab.key} disabled={busy}
    onClick={event => {
      const menu = event.currentTarget.closest("details");
      if (menu) { menu.open = false; menu.querySelector("summary")?.focus(); }
      onChoose(tab);
    }}>{tab.label}</button>;
  const auxiliary = tabs.filter(tab => auxiliaryTabs.has(tab.key));
  const current = auxiliary.find(tab => tab.key === active);
  return <div className="desk-business-tabs" role="group" aria-label={title + "栏目"}>
    {tabs.filter(tab => !auxiliaryTabs.has(tab.key)).map(button)}
    {!!auxiliary.length && <details className="family-manage desk-auxiliary" data-current={!!current}>
      <summary>{current ? "关联台账 · " + current.label : "关联台账"}</summary>
      <div>{auxiliary.map(button)}</div>
    </details>}
  </div>;
}

export function DeskToolbar({ onNew, onImport, onExport, onCategories, onReview, busy, exportReady }: {
  onNew: () => void; onImport: () => void; onExport: () => void; onCategories?: () => void; onReview?: () => void;
  busy: boolean; exportReady: boolean;
}) {
  function afterMenu(event: MouseEvent<HTMLButtonElement>, action: () => void) {
    const menu = event.currentTarget.closest("details");
    if (menu) { menu.open = false; menu.querySelector("summary")?.focus(); }
    action();
  }
  return <div className="workbench-actions">
    {onReview && <button type="button" onClick={onReview} disabled={busy}>三资凭证明细核对</button>}
    <button type="button" onClick={onImport} disabled={busy}>批量导入</button>
    <details className="family-manage desk-action-menu">
      <summary>更多操作</summary>
      <div>
        <button type="button" disabled={busy || !exportReady} onClick={event => afterMenu(event, onExport)}>导出 XLSX</button>
        {onCategories && <button type="button" disabled={busy} onClick={event => afterMenu(event, onCategories)}>管理类别</button>}
      </div>
    </details>
    <button type="button" className="archive-primary" disabled={busy} onClick={onNew}>新增记录</button>
  </div>;
}

export function DeskExtraColumns({ extra, enabled, change }: {
  extra: Field[]; enabled: string[]; change: (key: string, show: boolean) => void;
}) {
  return <details className="workbench-columns">
    <summary>显示列</summary>
    <div className="archive-tools">{extra.map(field => <label className="archive-check" key={field.key}>
      <input type="checkbox" checked={enabled.includes(field.key)} onChange={event => change(field.key, event.target.checked)} />
      {field.label}
    </label>)}</div>
  </details>;
}

export function DeskMetrics({ data, tab }: { data: Page; tab: Tab }) {
  if (!data.totals.length && data.groups.length < 2) return null;
  return <section className="desk-list-metrics" aria-label="查询统计">
    {!!data.totals.length && <dl>{data.totals.map(([label, value]) => <div key={label}>
      <dt>{label}</dt><dd>{value}</dd>
    </div>)}</dl>}
    {data.groups.length > 1 && <details className="family-manage desk-group-counts">
      <summary>查看分布</summary>
      <div className="desk-group-sheet"><p>当前结果中最多的 8 组</p><ul>{data.groups.map(([key, count]) =>
        <li key={key}><span>{tab.status ? optionLabel(tab.status, key) : key}</span><b>{count} 条</b></li>)}</ul></div>
    </details>}
  </section>;
}

export function DeskFilterLabels({ filter, tab, relatedLabel, onOrigin }: {
  filter: Filter; tab: Tab; relatedLabel?: string; onOrigin?: () => void;
}) {
  const badges = [
    filter.query.trim() && "关键词",
    filter.category.trim() && ((tab.category?.label ?? "类别") + "：" + filter.category.trim()),
    filter.status && (tab.status ? optionLabel(tab.status, filter.status) : filter.status),
    (filter.from || filter.to) && (filter.from || "不限") + " 至 " + (filter.to || "不限"),
    filter.archived && "已归档", filter.outstanding && "只看欠缴",
  ].filter(Boolean);
  if (!badges.length && !relatedLabel && !onOrigin) return null;
  return <div className="desk-filter-values" aria-label="已应用筛选">
    {(badges.length > 0 || relatedLabel) && <span>已应用</span>}
    {badges.map((value, i) => <span className="desk-filter-tag" key={i}>{value}</span>)}
    {relatedLabel && <span className="desk-filter-tag">关联：{relatedLabel}</span>}
    {onOrigin && <button type="button" className="desk-origin" onClick={onOrigin}>返回来源记录</button>}
  </div>;
}
