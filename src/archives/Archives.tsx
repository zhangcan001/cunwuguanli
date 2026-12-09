import { invoke } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { WorkbenchHeading } from "../Workbench";
import { DossierTimeline } from "./DossierTimeline";
import { ArchiveFiles } from "./ArchiveFiles";
import { FamilyEditor } from "./FamilyEditor";
import { ResidentCard } from "./ResidentCard";
import { Choice, HouseFields, ResidentFields, residentText } from "./Fields";
import { emptyHouse, emptyResident, errorText, label } from "./model";
import type { ArchiveKind, House, HouseInput, Page, Residence, ResidentInput, Row } from "./model";
import "./archives.css";

type Action = "adjust" | "head_change" | "split" | "merge";
type Selected = House | Residence;
type Filter = { query: string; status: string; page: number; options?: { ageMin?: number; ageMax?: number; byName: boolean } };

function RecordForm({ kind, id, selected, onDone, onCancel }: {
  kind: ArchiveKind; id: string | null; selected?: Selected; onDone: (id: string) => void; onCancel: () => void;
}) {
  const [resident, setResident] = useState<ResidentInput>(selected && "gender" in selected ? selected : emptyResident);
  const [house, setHouse] = useState<HouseInput>(selected && "members" in selected ? selected : emptyHouse);
  const [number, setNumber] = useState<string>();
  const [phone, setPhone] = useState<string>();
  const [eventType, setEventType] = useState("registration");
  const [eventDate, setEventDate] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const showEventDate = kind === "residents" && (id ? selected?.status !== resident.status : eventType === "move_in" || (eventType !== "birth" && resident.status !== "active"));

  async function save() {
    setBusy(true); setError("");
    try {
      const result = await invoke<string>(kind === "residents" ? "resident_save" : "household_save", {
        id, input: kind === "residents" ? { ...resident, idNumber: number, phone, eventType,
          eventDate: showEventDate && eventDate ? eventDate : undefined } : house,
      });
      onDone(result);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  return <form className="panel archive-panel" onSubmit={(e) => { e.preventDefault(); void save(); }}>
    <h2>{id ? "编辑档案" : "新建档案"}</h2>
    <fieldset disabled={busy}>
      {kind === "residents" ? <>
        <ResidentFields value={resident} onChange={setResident} />
        {!id && <Choice name="建档事项" value={eventType} values={["registration", "birth", "move_in"]} onChange={setEventType} />}
        <div className="archive-fields">
          {showEventDate && <label>变动生效日期（留空为今天）
            <input type="date" value={eventDate} onChange={(e) => setEventDate(e.target.value)} />
          </label>}
          <label>身份证号码<input autoComplete="off" maxLength={18} value={number ?? ""} onChange={(e) => setNumber(e.target.value || undefined)}
            placeholder={selected && "idMask" in selected ? selected.idMask ?? "" : "选填"} /></label>
          <label>联系电话<input autoComplete="off" maxLength={32} value={phone ?? ""} onChange={(e) => setPhone(e.target.value || undefined)}
            placeholder={selected && "phoneMask" in selected ? selected.phoneMask ?? "" : "选填"} /></label>
        </div>
        {selected && "idMask" in selected && <div className="archive-tools">
          {selected.idMask && <label className="archive-check"><input type="checkbox" checked={number === ""}
            onChange={(e) => setNumber(e.target.checked ? "" : undefined)} />清除已保存的身份证</label>}
          {selected.phoneMask && <label className="archive-check"><input type="checkbox" checked={phone === ""}
            onChange={(e) => setPhone(e.target.checked ? "" : undefined)} />清除已保存的电话</label>}
        </div>}
      </> : <HouseFields value={house} onChange={setHouse} />}
      {error && <p className="archive-error" role="alert">{error}</p>}
      <div className="archive-tools archive-actions">
        <button className="archive-primary">保存档案</button><button type="button" onClick={onCancel}>取消</button>
      </div>
    </fieldset>
  </form>;
}

function History({ rows }: { rows: Selected["history"] }) {
  return <section className="panel archive-panel">
    <h2>变动记录</h2>
    {rows.length ? <ul className="archive-history">{rows.map(([date, type, before, after], i) =>
      <li key={i}><strong>{date} · {label(type)}</strong> {before && before !== after ? label(before) + " → " : ""}{after ? label(after) : ""}</li>)}</ul> : <p>暂无变动记录。</p>}
  </section>;
}

function ResidenceDetails({ person, id }: { person: Residence; id: string }) {
  const tabs = ["基本信息", "家庭关系", "关联资料", "档案动态"] as const;
  const [tab, setTab] = useState<(typeof tabs)[number]>("基本信息");
  const [photoRevision, setPhotoRevision] = useState(0);
  return <>
    <ResidentCard person={person} owner={id} onPhotoSaved={() => setPhotoRevision(n => n + 1)} />
    <div className="resident-sections" role="group" aria-label="个人档案栏目">
      {tabs.map((name) => <button key={name} type="button" aria-pressed={tab === name} onClick={() => setTab(name)}>{name}</button>)}
    </div>
    {tab === "基本信息" && <section className="panel archive-panel">
      <h2>基本信息</h2>
      <dl className="archive-detail">
        {Object.entries(residentText).map(([field, title]) => <div key={field}>
          <dt>{title}</dt><dd>{person[field as keyof typeof residentText] || "—"}</dd>
        </div>)}
        <div><dt>电话</dt><dd>{person.phoneMask ?? "—"}</dd></div>
        <div><dt>备注</dt><dd>{person.remarks || "—"}</dd></div>
      </dl>
    </section>}
    {tab === "家庭关系" && <section className="panel archive-panel"><h2>家庭关系</h2>
      {person.memberships.length === 0 && <p>暂无家庭关系。</p>}
      <ul className="archive-history">{person.memberships.map(([houseId, name, role, start, end], i) =>
        <li key={i}><Link to={"/households?record=" + houseId}>{name}</Link> · {label(role)} · {start} 至 {end ?? "今"}</li>)}</ul>
    </section>}
    {tab === "关联资料" && <ArchiveFiles key={photoRevision} owner={id} kind="residents" />}
    {tab === "档案动态" && <><History rows={person.history} /><DossierTimeline kind="residents" id={id} /></>}
  </>;
}

function HouseDetails({ house, onAction }: { house: House; onAction: (action: Action) => void }) {
  const actions: Action[] = ["adjust", "head_change", "split", "merge"];
  return <>
    <section className="panel archive-panel"><h2>{house.name} · {house.number}</h2>
      <p>{label(house.status)} · {house.address || "住址未填写"}</p>{house.remarks && <p>{house.remarks}</p>}
    </section>
    <section className="panel archive-panel"><h2>当前成员</h2>
      {house.status !== "merged" && <div className="archive-tools">
        {actions.map((action) => <button key={action} type="button"
          disabled={action === "merge" ? house.members.length === 0 : action !== "adjust" && house.members.length < 2}
          onClick={() => onAction(action)}>{label(action)}</button>)}
      </div>}
      {house.members.length === 0 ? <p>暂无成员。</p> :
        <ul className="archive-history">{house.members.map((m) =>
          <li key={m.id}><Link to={"/residents?record=" + m.residentId}>{m.name}</Link> · {m.number} · {label(m.relationship)}</li>)}</ul>}
    </section>
    {house.terms.some((term) => term[4]) && <section className="panel archive-panel"><h2>历史成员关系</h2>
      <ul className="archive-history">{house.terms.filter((term) => term[4]).map(([name, number, role, start, end], i) =>
        <li key={i}>{name} · {number} · {label(role)} · {start} 至 {end}</li>)}</ul>
    </section>}
  </>;
}

export function Archives({ kind }: { kind: ArchiveKind }) {
  const [params, setParams] = useSearchParams();
  const id = params.get("record");
  const mode = params.get("mode");
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState("");
  const [filter, setFilter] = useState<Filter>({ query: "", status: "", page: 0 });
  const [data, setData] = useState<Page>();
  const [selected, setSelected] = useState<{ id: string; value: Selected }>();
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const [action, setAction] = useState<Action>();
  const [minAge, setMinAge] = useState("");
  const [maxAge, setMaxAge] = useState("");
  const [byName, setByName] = useState(false);
  const [hidden, setHidden] = useState<string[]>(() => kind === "residents" ? ["出生日期", "居住状态", "电话", "身份证"] : []);
  const [advanced, setAdvanced] = useState(false);
  const listScroll = useRef(0);
  const panel = useRef<HTMLDivElement>(null);
  const isResident = kind === "residents";
  const title = isResident ? "村民档案" : "家庭档案";
  const record = selected?.id === id ? selected.value : undefined;
  const isList = !id && mode !== "new";
  const fields: [string, (row: Row) => string | number][] = isResident ? [
    ["性别", (r) => label(r.gender)], ["出生日期", (r) => r.birthDate ?? "—"], ["年龄", (r) => r.age ?? "—"],
    ["所属家庭", (r) => r.secondary ?? "—"], ["居住状态", (r) => label(r.residenceStatus)],
    ["人口状态", (r) => label(r.status)], ["电话", (r) => r.phoneMask ?? "—"], ["身份证", (r) => r.idMask ?? "—"],
  ] : [
    ["户主", (r) => r.secondary ?? "—"], ["成员数", (r) => r.memberCount ?? 0],
    ["住址", (r) => r.address ?? "—"], ["状态", (r) => label(r.status)],
  ];
  const columns = fields.filter(([name]) => !hidden.includes(name));

  useLayoutEffect(() => {
    const main = panel.current?.closest("main");
    if (main && !isList) main.scrollTop = 0;
  }, [id, mode, isList]);

  useLayoutEffect(() => {
    if (!isList || !data) return;
    const main = panel.current?.closest("main");
    if (main) main.scrollTop = listScroll.current;
  }, [isList, data]);

  useEffect(() => {
    let active = true;
    setError("");
    if (isList) {
      setData(undefined);
      invoke<Page>("archive_list", { kind, ...filter }).then((page) => { if (active) setData(page); })
        .catch((e) => { if (active) setError(errorText(e)); });
    } else if (id) {
      setSelected(undefined);
      invoke<Selected>(isResident ? "resident_detail" : "household_detail", { id })
        .then((value) => { if (active) setSelected({ id, value }); })
        .catch((e) => { if (active) setError(errorText(e)); });
    }
    return () => { active = false; };
  }, [kind, isList, isResident, id, filter, reload]);

  function open(next: string | null, form?: "new" | "edit") {
    setAction(undefined);
    if (isList) listScroll.current = panel.current?.closest("main")?.scrollTop ?? 0;
    const search = new URLSearchParams();
    if (next) search.set("record", next);
    if (form) search.set("mode", form);
    setParams(search);
  }

  function saved(next: string) {
    setReload((n) => n + 1);
    open(next);
  }

  return <div className="business archive workbench-page" ref={panel}>
    <WorkbenchHeading section={"人口档案 / " + title} title={isResident && id && !mode ? "个人档案" : title}
      description={isList ? (isResident ? "按姓名、编号或家庭查找，打开档案查看个人资料与业务记录。" : "按家庭查看户主、成员关系与变动记录。") : undefined}
      actions={isList ? <>
        {isResident && <Link className="archive-import" to="/spreadsheet?from=residents">导入村民名册</Link>}
        <button className="archive-primary" onClick={() => open(null, "new")}>新增{isResident ? "村民" : "家庭"}</button>
      </> : <>
        <button onClick={() => open(null)}>{isResident && id && !mode ? "返回村民档案" : "返回列表"}</button>
        {!mode && id && record && record.status !== "merged" && !action && <button className="archive-primary" onClick={() => open(id, "edit")}>编辑档案</button>}
      </>} />
    {error && <p className="archive-error" role="alert">{error}</p>}
    {isList && <>
      <section className="panel archive-panel workbench-list">
      <form className="workbench-filters" onSubmit={(e) => {
        e.preventDefault(); listScroll.current = 0; setFilter({ query, status, page: 0, options: { byName, ageMin: minAge === "" ? undefined : Number(minAge), ageMax: maxAge === "" ? undefined : Number(maxAge) } });
      }}>
        <div className="workbench-filter-row">
        <label className="workbench-search">{isResident ? "姓名、编号、家庭或完整身份证" : "家庭编号、家庭名称、成员或住址"}
          <input value={query} autoComplete="off" maxLength={100} placeholder={isResident ? "输入姓名或档案编号" : "输入家庭名称或家庭编号"} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <Choice name="状态筛选" value={status} values={isResident ? ["", "active", "moved_out", "deceased"] : ["", "active", "merged"]}
          onChange={setStatus} />
        <button className="archive-primary">查询</button>
        <button type="button" aria-expanded={advanced} aria-controls="archive-advanced" onClick={() => setAdvanced(value => !value)}>更多筛选</button>
        </div>
        <div id="archive-advanced" className="workbench-filter-row workbench-advanced" hidden={!advanced}>
        {isResident && <>
          <label>最小年龄<input type="number" min="0" max="65535" value={minAge} onChange={(e) => setMinAge(e.target.value)} /></label>
          <label>最大年龄<input type="number" min="0" max="65535" value={maxAge} onChange={(e) => setMaxAge(e.target.value)} /></label>
        </>}
        <label>排序<select value={byName ? "name" : "number"} onChange={(e) => setByName(e.target.value === "name")}>
          <option value="number">档案编号</option><option value="name">名称</option>
        </select></label>
        </div>
        <div className="workbench-list-head">
          <div><h2>档案列表</h2>{data && <small>第 {filter.page + 1} 页 · 本页 {data.rows.length} 条</small>}</div>
          <div className="workbench-actions">
            <button type="button" className="workbench-quiet" onClick={() => { listScroll.current = 0; setQuery(""); setStatus(""); setMinAge(""); setMaxAge(""); setByName(false); setFilter({ query: "", status: "", page: 0 }); }}>重置</button>
            <details className="workbench-columns"><summary>显示列</summary><div className="archive-tools">
          {fields.map(([name]) => <label className="archive-check" key={name}>
            <input type="checkbox" checked={!hidden.includes(name)} onChange={(e) => {
              const show = e.target.checked;
              setHidden((previous) => show ? previous.filter((column) => column !== name) : [...previous, name]);
            }} />{name}
          </label>)}
        </div></details>
          </div>
        </div>
      </form>
        {!data && !error && <p role="status">正在加载档案…</p>}
        {data?.rows.length === 0 && <p className="workbench-empty">没有符合条件的档案。可调整查询条件，或新建档案。</p>}
        {!!data?.rows.length && <div className="archive-table"><table>
          <thead><tr>
            <th scope="col">{isResident ? "档案编号" : "家庭编号"}</th>
            <th scope="col">{isResident ? "姓名" : "家庭名称"}</th>
            {columns.map(([name]) => <th scope="col" key={name}>{name}</th>)}
          </tr></thead>
          <tbody>{data.rows.map((r) => <tr key={r.id}>
            <td className="workbench-number">{r.number}</td>
            <td><Link className="workbench-record" to={"?record=" + r.id}
              onClick={() => { listScroll.current = panel.current?.closest("main")?.scrollTop ?? 0; }}>{r.name}</Link></td>
            {columns.map(([name, value]) => <td key={name}>{name === "状态" || name === "人口状态" ?
              <span className="workbench-status" data-status={r.status}>{value(r)}</span> : value(r)}</td>)}
          </tr>)}</tbody>
        </table></div>}
        {data && (data.more || filter.page > 0) && <div className="archive-tools archive-actions">
          <button type="button" disabled={filter.page === 0} onClick={() => { listScroll.current = 0; setFilter({ ...filter, page: filter.page - 1 }); }}>上一页</button>
          <span>第 {filter.page + 1} 页</span><button type="button" disabled={!data.more}
            onClick={() => { listScroll.current = 0; setFilter({ ...filter, page: filter.page + 1 }); }}>下一页</button>
        </div>}
      </section>
    </>}
    {id && !record && !error && <p role="status">正在加载档案…</p>}
    {(mode === "new" || (mode === "edit" && record)) &&
      <RecordForm key={id ?? "new"} kind={kind} id={id} selected={record} onDone={saved} onCancel={() => open(id)} />}
    {!mode && id && record && <>
      {"members" in record ? <div className="workbench-house-detail">
        <div>
          <HouseDetails house={record} onAction={setAction} />
          {action && <FamilyEditor key={id + action} id={id} house={record} action={action} onDone={saved} onCancel={() => setAction(undefined)} />}
        </div>
        <div>
          <History rows={record.history} />
          <DossierTimeline key={kind + id} kind={kind} id={id} />
          <ArchiveFiles key={id} owner={id} kind={kind} />
        </div>
      </div> : <ResidenceDetails key={id} id={id} person={record} />}
    </>}
  </div>;
}
