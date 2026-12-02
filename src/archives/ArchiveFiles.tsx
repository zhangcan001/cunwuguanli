import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { errorText } from "./model";
import type { ArchiveKind } from "./model";

type FileRecord = { id: string; name: string; size: number };
const sizeLimit = 8 * 1024 * 1024;

function encode(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject("无法读取选中的文件。");
    reader.onload = () => resolve(String(reader.result).split(",", 2)[1] ?? "");
    reader.readAsDataURL(file);
  });
}

export function ArchiveFiles({ kind, owner }: { kind: ArchiveKind; owner: string }) {
  const [files, setFiles] = useState<FileRecord[]>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    let active = true;
    invoke<FileRecord[]>("archive_file_list", { kind, owner })
      .then((rows) => { if (active) setFiles(rows); })
      .catch((e) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [kind, owner, refresh]);

  async function upload(file: File) {
    setError("");
    if (file.size > sizeLimit) { setError("附件上限为 8 MiB。"); return; }
    setBusy(true);
    try {
      await invoke("archive_file", { kind, owner, name: file.name, data: await encode(file) });
      setRefresh((n) => n + 1);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  async function download(file: FileRecord) {
    setError(""); setBusy(true);
    try {
      const encoded = await invoke<string>("archive_file_read", { kind, owner, id: file.id });
      const decoded = Uint8Array.from(atob(encoded), (byte) => byte.charCodeAt(0));
      const url = URL.createObjectURL(new Blob([decoded], { type: "application/octet-stream" }));
      const link = document.createElement("a");
      link.href = url; link.download = file.name;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 15000);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  return <section className="panel archive-panel">
    <h2>附件</h2>
    <label>选择附件（单件 8 MiB）<input type="file" disabled={busy} onChange={(e) => {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (file) void upload(file);
    }} /></label>
    {error && <p className="archive-error" role="alert">{error}</p>}
    {busy && <p role="status">正在处理附件…</p>}
    {files?.length === 0 && <p>暂无附件。</p>}
    {files?.map((file) => <div className="archive-file" key={file.id}>
      <span>{file.name} · {Math.ceil(file.size / 1024)} KiB</span>
      <button type="button" disabled={busy} onClick={() => void download(file)}>导出副本</button>
    </div>)}
  </section>;
}
