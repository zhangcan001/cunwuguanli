import type { ReactNode } from "react";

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
