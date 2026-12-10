import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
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
  const [closeError, setCloseError] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    const window = getCurrentWindow();
    let disposed = false;
    const listener = window.onCloseRequested(event => {
      if (disposed) { event.preventDefault(); return; }
      if (!active.current) return;
      event.preventDefault();
      setLocal(() => () => { void window.destroy().catch(() => setCloseError(true)); });
    });
    return () => { disposed = true; void listener.then(unlisten => unlisten(), () => undefined); };
  }, []);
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
    if (local) {
      blocked?.reset();
      run(local);
    } else if (blocked) blocked.proceed();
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
    {closeError && <SheetDialog title="无法关闭窗口" close={() => setCloseError(false)}>
      <p role="alert">请再试一次关闭窗口。</p>
    </SheetDialog>}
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
