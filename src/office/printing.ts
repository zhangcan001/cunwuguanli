
import { invoke } from "@tauri-apps/api/core";

export type PrintSource = "document" | "report" | "ledger" | "meeting" | "voters" | "receipt" | "public";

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
  const request = { title, source, attachment: attachment || null };
  const key = await invoke<string>("office_print_start", { request });
  try {
    window.print();
  } catch (failure) {
    await invoke("office_print_finish", { key, submitted: false });
    throw failure;
  }
  await invoke("office_print_finish", { key, submitted: true });
}
