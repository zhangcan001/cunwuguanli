import { createContext, useCallback, useContext, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useBlocker } from "react-router-dom";
import { SheetDialog } from "./components";
import "./specialty/specialty.css";

type Editing = { save: () => Promise<boolean>; busy: boolean };
type Guard = { active: { current: Editing | undefined }; run: (change: () => void) => void; leave: (change: () => void) => void };
const EditContext = createContext<Guard | null>(null);

export function EditProtection({ children }: { children: ReactNode }) {
  const active = useRef<Editing>(undefined);
  const permitted = useRef(false);
  const [local, setLocal] = useState<() => void>();
  const [saving, setSaving] = useState(false);
  const blocker = useBlocker(({currentLocation, nextLocation}) => !!active.current && !permitted.current &&
    (currentLocation.pathname !== nextLocation.pathname || currentLocation.search !== nextLocation.search || currentLocation.hash !== nextLocation.hash));
  const run = useCallback((change: () => void) => {
    permitted.current = true;
    try { change(); } finally { permitted.current = false; }
  }, []);
  const leave = useCallback((change: () => void) => {
    if (active.current) setLocal(() => change);
    else change();
  }, []);
  const prompted = blocker.state === "blocked" || !!local;
  const blocked = blocker.state === "blocked" ? blocker : undefined;
  const close = () => { blocked?.reset(); setLocal(undefined); };
  const proceed = () => {
    setLocal(undefined);
    if (blocked) blocked.proceed();
    else if (local) run(local);
  };
  const saveAndLeave = async () => {
    if (!active.current || active.current.busy) return;
    setSaving(true);
    try {
      if (await active.current.save()) proceed();
      else close();
    } finally {
      setSaving(false);
    }
  };
  return <EditContext.Provider value={{ active, run, leave }}>
    {children}
    {prompted && <SheetDialog title="有未保存的修改" close={() => { if (!saving) close(); }}>
      <p>离开前可以保存修改，或继续编辑。</p>
      <div className="special-dialog-actions">
        <button type="button" disabled={saving} onClick={close}>继续编辑</button>
        <button type="button" disabled={saving || active.current?.busy} onClick={proceed}>放弃修改</button>
        <button type="button" className="archive-primary" disabled={saving || active.current?.busy} onClick={() => void saveAndLeave()}>
          {saving ? "正在保存…" : "保存并离开"}
        </button>
      </div>
    </SheetDialog>}
  </EditContext.Provider>;
}

export function useEditGuard() { return useContext(EditContext); }

export function useEditProtection(dirty: boolean, busy: boolean, save: () => Promise<boolean>) {
  const guard = useEditGuard();
  const saveRef = useRef(save);
  useLayoutEffect(() => { saveRef.current = save; }, [save]);
  const active = guard?.active;
  useLayoutEffect(() => {
    if (!dirty || !active) return;
    const current = { busy, save: () => saveRef.current() };
    active.current = current;
    return () => { if (active.current === current) active.current = undefined; };
  }, [active, dirty, busy]);
  return guard;
}
