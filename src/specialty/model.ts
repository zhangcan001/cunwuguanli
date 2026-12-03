
export type Field = {
  key: string;
  label: string;
  kind: "text" | "notes" | "date" | "year" | "month" | "money" | "measure" | "select" | "link" | "category";
  required: boolean;
  fixed: boolean;
  choices: [string, string][];
  target: string | null;
  private: boolean;
};

export type Tab = {
  key: string;
  label: string;
  fields: Field[];
  columns: Field[];
  status: Field | null;
  date: Field | null;
  category: Field | null;
  editable: boolean;
  printArchived: boolean;
  restorable: boolean;
  attachment: boolean;
  print: string | null;
};

export type Row = {
  id: string;
  values: Record<string, string>;
  labels: Record<string, string>;
  revision: string;
  archived: boolean;
};

export type Page = {
  rows: Row[];
  total: number;
  groups: [string, number][];
  totals: [string, string][];
};

export type Filter = {
  query: string;
  category: string;
  status: string;
  from: string;
  to: string;
  archived: boolean;
  outstanding?: boolean;
  linked?: [string, string];
};

export type Category = { code: string; name: string; enabled: boolean };
export type Related = { field: string; id: string; label: string; outstanding?: boolean };

export const emptyFilter: Filter = { query: "", category: "", status: "", from: "", to: "", archived: false };
export const pageSize = 25;
export const optionLabel = (field: Field, value: string) =>
  field.choices.find(([code]) => code === value)?.[1] ?? value;

export function display(row: Row, field: Field) {
  const value = row.labels[field.key] || row.values[field.key];
  return value ? optionLabel(field, value) : "—";
}
