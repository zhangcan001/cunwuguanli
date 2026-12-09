import { useEffect, useRef, type ReactNode } from "react";

export function WorkbenchHeading({ section, title, description, actions }: {
  section: string; title: string; description?: string; actions?: ReactNode;
}) {
  return <header className="workbench-heading">
    <div><p className="workbench-eyebrow">{section}</p><h1>{title}</h1>
      {description && <p className="workbench-description">{description}</p>}
    </div>
    {actions && <div className="workbench-actions">{actions}</div>}
  </header>;
}

export function RecordHeading({ id, path, title, status, facts, actions, focus = true }: {
  id: string; path: string; title: string; status: ReactNode; facts: [string, ReactNode][]; actions: ReactNode; focus?: boolean;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (focus) heading.current?.focus({ preventScroll: true });
  }, [focus]);
  return <header className="record-heading">
    <p className="workbench-eyebrow">{path}</p>
    <div className="record-heading-line">
      <div className="record-heading-name"><h1 ref={heading} tabIndex={-1} id={id}>{title}</h1>{status}</div>
      <div className="workbench-actions">{actions}</div>
    </div>
    <dl className="record-facts">{facts.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
  </header>;
}
