
import { invoke } from "@tauri-apps/api/core";

export type PrintSource = "document" | "report" | "ledger" | "meeting" | "voters" | "receipt" | "public";
type Paper = "A4" | "A5" | "Letter";
type Preferences = { paper: Paper; printer: string };
const widths: Record<Paper,string> = { A4:"210mm", A5:"148mm", Letter:"215.9mm" };

export function printPreferences(fixed: boolean) {
  return invoke<Preferences>("office_print_preferences", { fixed });
}

export async function withPrintPaper<T>(paper: Paper, produce: () => Promise<T>): Promise<T> {
  const selected: Paper = Object.hasOwn(widths,paper) ? paper : "A4";
  const style = document.createElement("style");
  style.textContent="@page {size:"+selected+";margin:0} .office-render-surface {width:"+widths[selected]+"}";
  document.head.append(style);
  try { return await produce(); }
  finally { style.remove(); }
}

export async function withPrintSurface<T>(content: HTMLElement, produce: () => Promise<T>): Promise<T> {
  const surface = document.createElement("main");
  surface.className = "office-render-surface";
  surface.append(content);
  document.body.append(surface);
  document.body.classList.add("office-rendering");
  try {
    await document.fonts.ready;
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    return await produce();
  } finally {
    document.body.classList.remove("office-rendering");
    surface.remove();
  }
}

export async function systemPrint(title: string, source: PrintSource, attachment?: string) {
  const {paper}=await printPreferences(source==="document");
  const request = { title, source, attachment: attachment || null };
  const key = await invoke<string>("office_print_start", { request });
  try {
    await withPrintPaper(paper,async()=>window.print());
  } catch (failure) {
    await invoke("office_print_finish", { key, submitted: false });
    throw failure;
  }
  await invoke("office_print_finish", { key, submitted: true });
}
