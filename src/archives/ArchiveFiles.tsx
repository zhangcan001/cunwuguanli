import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { errorText } from "./model";
import { encodeFile, saveLocalCopy } from "../localFiles";

type FileRecord = { id: string; name: string; size: number; created_at: string; voided_at?: string };
const sizeLimit = 8 * 1024 * 1024;

export function ArchiveFiles({ kind, owner, readOnly = false, archiveSet = false }: {
  kind: string; owner: string; readOnly?: boolean; archiveSet?: boolean;
}) {
  const [files, setFiles] = useState<FileRecord[]>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [confirmVoid, setConfirmVoid] = useState<FileRecord>();
  const [voided,setVoided]=useState(false);
  const [keyword,setKeyword]=useState("");
  const displayed=files?.filter(file=>file.name.toLowerCase().includes(keyword.trim().toLowerCase()));
  const [restoring,setRestoring]=useState<FileRecord>();
  useEffect(() => {
    let active = true;
    invoke<FileRecord[]>("archive_file_list", { kind, owner, voided })
      .then((rows) => { if (active) setFiles(rows); })
      .catch((e) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [kind, owner, refresh, voided]);

  async function upload(picked: File[]) {
    setError(""); setMessage("");
    const limit = archiveSet ? 4 * sizeLimit : sizeLimit;
    const oversized = picked.filter(file => file.size > limit);
    if (oversized.length) {
      setError("未保存任何文件，以下文件超过单件 " + limit / (1024 * 1024) + " MiB：" +
        oversized.map(file => file.name).join("、") + "。请拆分后重选。");
      return;
    }
    setBusy(true);
    let saved = 0;
    try {
      for (const file of picked) {
        try {
          await invoke("archive_file", { kind, owner, name: file.name, data: await encodeFile(file) });
          saved++;
        } catch (e) {
          throw file.name + "：" + errorText(e);
        }
      }
      if (archiveSet) setMessage("已归档 " + saved + " 件资料。");
    } catch (e) {
      setError(archiveSet ? "已保存 " + saved + " 件，剩余文件未保存，请只重选未保存的文件。 " + errorText(e) : errorText(e));
    } finally {
      if (saved) setRefresh(n => n + 1);
      setBusy(false);
    }
  }

  async function download(file: FileRecord) {
    setError(""); setBusy(true);
    try {
      const encoded = await invoke<string>("archive_file_read", { kind, owner, id: file.id });
      saveLocalCopy(file.name, encoded);
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  async function voidFile(file: FileRecord) {
    setError(""); setMessage(""); setBusy(true);
    try {
      await invoke("archive_project_file_void", { owner, id: file.id });
      setConfirmVoid(undefined);
      setFiles(previous => previous?.filter(item => item.id !== file.id));
      setRefresh(n => n + 1);
      setMessage("已作废所选资料。");
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  return <section className="panel archive-panel">
    <h2>{archiveSet ? "项目资料" : "附件"}</h2>
    {archiveSet && !readOnly && <p>可一次选中多件资料，也可选一个整理好的压缩包，不需要逐件分类。</p>}
    {archiveSet && <button type="button" disabled={busy || !!restoring || !!confirmVoid}
      onClick={()=>{setVoided(v=>!v);setFiles(undefined);setError("");setMessage("");}}>{voided?"返回有效资料":"查看已作废资料"}</button>}
    {!readOnly && !voided && <label>{archiveSet ? "选择归档资料（可多选，单件 32 MiB）" : "选择附件（单件 8 MiB）"}
      <input type="file" multiple={archiveSet} disabled={busy || !!confirmVoid} onChange={(e) => {
        const picked = Array.from(e.target.files ?? []);
        e.target.value = "";
        if (picked.length) void upload(picked);
      }} />
    </label>}
    {error && <p className="archive-error" role="alert">{error}</p>}
    {message && <p role="status">{message}</p>}
    {busy && <p role="status">正在处理附件…</p>}
    {archiveSet && <label>按资料文件名查找<input value={keyword} onChange={event=>setKeyword(event.target.value)} /></label>}
    {displayed?.length === 0 && <p>{voided?"暂无已作废资料。":"暂无附件。"}</p>}
    {displayed?.map((file) => <div className="archive-file" key={file.id}>
      <span>{file.name} · {Math.ceil(file.size / 1024)} KiB</span>
      {archiveSet && <time dateTime={file.created_at}>{new Date(file.created_at).toLocaleString("zh-CN")}</time>}
      <div className="archive-actions">
        {!voided && <button type="button" disabled={busy} onClick={() => void download(file)}>导出副本</button>}
        {voided && !readOnly && <button type="button" disabled={busy || !!restoring} onClick={()=>setRestoring(file)}>恢复 {file.name}</button>}
        {archiveSet && !readOnly && !voided && <button type="button" disabled={busy || !!confirmVoid}
          aria-label={"作废资料 " + file.name} onClick={() => { setConfirmVoid(file); setError(""); setMessage(""); }}>作废</button>}
      </div>
    </div>)}
    {restoring && <div className="special-warning" role="group" aria-label="确认恢复资料">
      <p>校验完整性后，将「{restoring.name}」恢复到此项目的有效资料。</p>
      <button type="button" disabled={busy} onClick={()=>setRestoring(undefined)}>取消</button>
      <button type="button" disabled={busy} onClick={async ()=>{
        setBusy(true);setError("");
        try {
          await invoke("archive_project_file_restore",{owner,id:restoring.id,confirmed:true});
          setRestoring(undefined);setRefresh(r=>r+1);setMessage("已恢复资料。");
        } catch(e) {setError(errorText(e));} finally {setBusy(false);}
      }}>确认恢复资料</button>
    </div>}
    {confirmVoid && <div className="special-warning" role="group" aria-label="确认作废资料">
      <p>将 {new Date(confirmVoid.created_at).toLocaleString("zh-CN")} 上传的「{confirmVoid.name}」标记为作废。它将从项目和资料中心列表中移除。</p>
      <div className="archive-actions">
        <button type="button" disabled={busy} onClick={() => setConfirmVoid(undefined)}>取消</button>
        <button type="button" disabled={busy} onClick={() => void voidFile(confirmVoid)}>确认作废</button>
      </div>
    </div>}
  </section>;
}
