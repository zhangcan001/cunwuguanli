import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useEditProtection } from "../EditProtection";
import { Choice, HouseFields } from "./Fields";
import { emptyHouse, errorText, label } from "./model";
import type { House, Member, Page, Row } from "./model";

type Action = "adjust" | "head_change" | "split" | "merge";
type Place = "source" | "target" | "remove";
type Assignment = { residentId: string; name: string; number: string; relationship: string; place: Place };

function assignments(members: Member[], place: Place): Assignment[] {
  return members.map((m) => ({ residentId: m.residentId, name: m.name, number: m.number, relationship: m.relationship, place }));
}

function Lookup({ kind, onPick, allowed }: {
  kind: "residents" | "households"; onPick: (row: Row) => void; allowed: (row: Row) => boolean;
}) {
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<Page>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function search(page = 0) {
    setBusy(true); setError("");
    try {
      const next = await invoke<Page>("archive_list", { kind, query, status: "", page });
      setRows((current) => ({ more: next.more, rows: page ? [...current?.rows ?? [], ...next.rows] : next.rows }));
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }
  return <div className="archive-picker">
    <div className="archive-tools"><label>{kind === "residents" ? "查找可添加的村民" : "查找目标家庭"}<input value={query} onChange={(e) => { setQuery(e.target.value); setRows(undefined); }} maxLength={100} /></label>
      <button type="button" disabled={busy} onClick={() => void search()}>查询可选档案</button></div>
    {error && <p role="alert">{error}</p>}
    {rows && <div className="archive-options">
      {rows.rows.filter(allowed).map((r) => <button type="button" onClick={() => onPick(r)} key={r.id}>{r.name} · {r.number}</button>)}
      {!rows.rows.some(allowed) && <p>本页没有匹配的可选档案。</p>}
      {rows.more && <button type="button" disabled={busy} onClick={() => void search(Math.floor(rows.rows.length / 25))}>更多结果</button>}
    </div>}
  </div>;
}

export function FamilyEditor({ id, house, action, onDone, onCancel }: {
  id: string; house: House; action: Action; onDone: (id: string) => void; onCancel: () => void;
}) {
  const [original] = useState(() => assignments(house.members, action === "merge" ? "target" : "source"));
  const [members, setMembers] = useState(original);
  const [target, setTarget] = useState<{ id: string; house: House }>();
  const [newHouse, setNewHouse] = useState(emptyHouse);
  const [remarks, setRemarks] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const form = useRef<HTMLFormElement>(null);
  const dirty = !!target || remarks !== "" || Object.values(newHouse).some(Boolean) ||
    members.length !== original.length || members.some((member, i) => {
      const old = original[i];
      return !old || member.residentId !== old.residentId || member.place !== old.place || member.relationship !== old.relationship;
    });
  const protection = useEditProtection(dirty || busy, busy, async () => !!form.current?.reportValidity() && !!(await save()));

  async function selectTarget(row: Row) {
    setBusy(true); setError("");
    try {
      const result = await invoke<House>("household_detail", { id: row.id });
      setTarget({ id: row.id, house: result });
      setMembers([...assignments(house.members, "target"), ...assignments(result.members, "target")]);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  async function save() {
    if (busy) return;
    if (action === "merge" && !target) { setError("请先选择要并入的家庭。"); return; }
    setError(""); setBusy(true);
    const group = (place: Place) => members.filter((m) => m.place === place)
      .map(({ residentId, relationship }) => ({ residentId, relationship, head: relationship === "head" }));
    try {
      return await invoke<string>("family_change", { data: {
        kind: action, sourceId: id, targetId: target?.id,
        newHousehold: action === "split" ? newHouse : undefined, remarks,
        expectedSource: house.members.map((m) => m.id), expectedTarget: target?.house.members.map((m) => m.id) ?? [],
        source: group("source"), target: group("target"),
      } });
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  return <form ref={form} className="panel archive-panel" onSubmit={(e) => {
    e.preventDefault();
    void save().then(result => {
      if (result) protection ? protection.run(() => onDone(result)) : onDone(result);
    });
  }}>
    <h2>{label(action)}</h2>
    <fieldset disabled={busy}>
      {action === "split" && <><h3>新家庭资料</h3><HouseFields value={newHouse} onChange={setNewHouse} /></>}
      {action === "merge" && <>
        {target && <p>并入 {target.house.name} · {target.house.number}</p>}
        <Lookup kind="households" allowed={(row) => row.id !== id && row.status !== "merged"}
          onPick={(row) => void selectTarget(row)} />
      </>}
      {action === "adjust" && <Lookup kind="residents"
        allowed={(row) => !row.secondary && !members.some((m) => m.residentId === row.id)}
        onPick={(row) => setMembers((all) => [...all, { residentId: row.id, name: row.name, number: row.number, relationship: "other", place: "source" }])} />}
      <p>每个有成员的家庭须指定一名户主。请核对其他成员与该户主的关系。</p>
      <div className="archive-member-edit">
        {members.map((m, index) => <div key={m.residentId} className="archive-member-line">
          <strong>{m.name} · {m.number}</strong>
          {(action === "split" || action === "adjust") && <label>去向<select value={m.place} onChange={(e) => {
            const place = e.target.value as Place;
            setMembers((all) => all.map((item, i) => i === index ? { ...item, place } : item));
          }}>
            <option value="source">留在原家庭</option>
            {action === "split" ? <option value="target">迁入新家庭</option> : <option value="remove">退出家庭</option>}
          </select></label>}
          {m.place !== "remove" && <Choice name={m.name + "与户主的关系"} value={m.relationship}
            values={["head", "spouse", "child", "parent", "sibling", "other"]} onChange={(relationship) =>
              setMembers((all) => all.map((item, i) => i === index ? { ...item, relationship } : item))} />}
        </div>)}
      </div>
      <label>变动说明<textarea maxLength={2000} value={remarks} onChange={(e) => setRemarks(e.target.value)} /></label>
      {error && <p className="archive-error" role="alert">{error}</p>}
      <div className="archive-tools archive-actions">
        <button className="archive-primary" disabled={action === "merge" && !target}>保存变更</button>
        <button type="button" onClick={() => protection ? protection.leave(onCancel) : onCancel()}>取消</button>
      </div>
    </fieldset>
  </form>;
}
