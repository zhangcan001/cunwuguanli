import { useEffect, useRef, type PropsWithChildren, type ReactNode } from "react";

export function SheetDialog({ title, children, close, className = "" }: {
  title: string; children: ReactNode; close: () => void; className?: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => { if (dialog?.open) dialog.close(); };
  }, []);
  return <dialog ref={ref} className={"archive special-dialog " + className}
    aria-label={title} onCancel={e => { e.preventDefault(); close(); }}>
    <header className="special-dialog-head"><h2>{title}</h2><button type="button" onClick={close}>关闭</button></header>
    {children}
  </dialog>;
}

export function Panel({ title, children }: PropsWithChildren<{ title: string }>) {
  return (
    <section className="panel">
      <h2>{title}</h2>
      {children}
    </section>
  );
}
