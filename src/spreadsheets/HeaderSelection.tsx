import { useState } from "react";

export type HeaderRange = { start: number; end: number };
export type DetectedHeaders = {
  headers: string[]; mapping: Record<string, number>; header: HeaderRange;
  needsHeaderConfirmation: boolean; skippedRows: number; fields: [string, string][]; suggestions: Record<string, number[]>;
};

export function HeaderSelection({ result, busy, onApply }: {
  result: DetectedHeaders; busy: boolean; onApply: (value: HeaderRange) => void;
}) {
  const [start, setStart] = useState(String(result.header.start));
  const [end, setEnd] = useState(String(result.header.end));
  const a = Number(start), b = Number(end);
  const valid = Number.isSafeInteger(a) && Number.isSafeInteger(b) && a > 0 && b >= a && b - a < 4;
  return <div>
    <p role={result.needsHeaderConfirmation ? "alert" : undefined}>
      {result.needsHeaderConfirmation ? "无法可靠识别表头。请按原表行号核对并应用表头后，再生成预览。" :
        "当前表头：原表第 " + result.header.start + (result.header.start === result.header.end ? "" : " 至 " + result.header.end) + " 行。"}
      {result.skippedRows > 0 && " 已跳过 " + result.skippedRows + " 条明确标记的合计或说明行。"}
    </p>
    <details open={result.needsHeaderConfirmation || undefined}>
      <summary>调整表头行</summary>
      <div className="archive-tools">
        <label>表头起始行<input type="number" min={1} value={start} onChange={event => setStart(event.target.value)} disabled={busy} /></label>
        <label>表头结束行<input type="number" min={1} value={end} onChange={event => setEnd(event.target.value)} disabled={busy} /></label>
        <button type="button" disabled={!valid || busy} onClick={() => onApply({ start: a, end: b })}>应用表头</button>
      </div>
    </details>
  </div>;
}
