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
  const [report,setReport]=useState<{file: File; error: string | null}[]>([]);
  useEffect(() => {
    let active = true;
    invoke<FileRecord[]>("archive_file_list", { kind, owner, voided })
      .then((rows) => { if (active) setFiles(rows); })
      .catch((e) => { if (active) setError(errorText(e)); });
    return () => { active = false; };
  }, [kind, owner, refresh, voided]);

  async function uploadProject(picked: File[], retry = false) {
    setBusy(true); setError(""); setMessage("");
    if (!retry) setReport([]);
    const results: {file: File; error: string | null}[] = [];
    try {
      for (const file of picked) {
        try {
          if (file.size > 4 * sizeLimit) throw "超过 32 MiB，请拆分后重选。";
          await invoke("archive_file", { kind, owner, name: file.name, data: await encodeFile(file) });
          results.push({file, error:null});
        } catch (e) { results.push({file, error:errorText(e)}); }
      }
      setReport(before => retry ? before.map(row => results.find(result => result.file === row.file) ?? row) : results);
      const saved = results.filter(row => row.error === null).length;
      if (saved) setRefresh(n => n+1);
      setMessage(saved === results.length ? "已归档 " + saved + " 件资料。" :
        "本次成功 " + saved + " 件，失败 " + (results.length - saved) + " 件。");
    } finally { setBusy(false); }
  }

  async function upload(picked: File[]) {
    if (archiveSet) return uploadProject(picked);
    setError(""); setMessage("");
    const limit = sizeLimit;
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
      if (saved) setMessage("附件已保存。");
    } catch (e) {
      setError(errorText(e));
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

  const picker = !readOnly && !voided && <label className={archiveSet ? "desk-file-picker" : undefined}>
    <span>{archiveSet ? "选择归档资料（可多选，单件 32 MiB）" : "选择附件（单件 8 MiB）"}</span>
    <input type="file" multiple={archiveSet} disabled={busy || !!confirmVoid} onChange={(e) => {
      const picked = Array.from(e.target.files ?? []);
      e.target.value = "";
      if (picked.length) void upload(picked);
    }} />
  </label>;
  function fileActions(file: FileRecord) {
    return <div className="desk-file-actions">
      {!voided && <button type="button" disabled={busy} onClick={() => void download(file)}>导出副本</button>}
      {voided && !readOnly && <button type="button" disabled={busy || !!restoring} onClick={() => setRestoring(file)}>恢复 {file.name}</button>}
      {archiveSet && !readOnly && !voided && <button type="button" disabled={busy || !!confirmVoid}
        aria-label={"作废资料 " + file.name} onClick={() => { setConfirmVoid(file); setError(""); setMessage(""); }}>作废</button>}
    </div>;
  }

  return <section className={"panel archive-panel" + (archiveSet ? " desk-project-files" : "")}>
    {archiveSet ? <header className="desk-file-heading">
      <div><h2>项目资料</h2><p>整套原文件归档，可一次多选，也可选压缩包，不用分类。</p></div>
      <button type="button" disabled={busy || !!restoring || !!confirmVoid}
        onClick={() => { setVoided(v => !v); setFiles(undefined); setKeyword(""); setError(""); setMessage(""); }}>
        {voided ? "返回有效资料" : "查看已作废资料"}
      </button>
    </header> : <h2>附件</h2>}
    {archiveSet ? <div className="desk-file-filters">
      <label>按资料文件名查找<input value={keyword} onChange={event => setKeyword(event.target.value)} /></label>
      {picker}
    </div> : picker}
    {error && <p className="archive-error" role="alert">{error}</p>}
    {message && <p role="status">{message}</p>}
    {busy && <p role="status">正在处理附件…</p>}
    {archiveSet && !voided && !!report.length && <details open>
      <summary>本批归档结果</summary>
      <ul>{report.map(({file,error},index) => <li key={index}>{file.name}：{error ?? "已归档"}</li>)}</ul>
      {report.some(row => row.error && row.file.size <= 4 * sizeLimit) &&
        <button type="button" disabled={busy} onClick={() => void uploadProject(
          report.filter(row=>row.error && row.file.size <= 4 * sizeLimit).map(row=>row.file), true)}>
          仅重试失败项
        </button>}
    </details>}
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
    {archiveSet ? <div className="archive-table desk-file-table">
      <table aria-label={voided ? "已作废资料" : "有效项目资料"}>
        <thead><tr><th scope="col">原文件 / 大小</th><th scope="col">归档时间</th><th scope="col">操作</th></tr></thead>
        <tbody>
          {!displayed?.length && <tr><td colSpan={3} className="workbench-empty">
            {error && !files ? "暂未取得资料清单。" : !files ? "正在读取资料…" :
              files.length ? "没有匹配此文件名的资料。" : voided ? "暂无已作废资料。" :
                readOnly ? "这个项目没有已归档的资料。" : "暂无资料。选择整套文件或压缩包即可归档。"}
          </td></tr>}
          {displayed?.map(file => <tr key={file.id} className="archive-file desk-file-row">
            <td>{file.name} <small>· {Math.ceil(file.size / 1024)} KiB</small></td>
            <td><time dateTime={file.created_at}>{new Date(file.created_at).toLocaleString("zh-CN")}</time></td>
            <td>{fileActions(file)}</td>
          </tr>)}
        </tbody>
      </table>
    </div> : <>
      {displayed?.length === 0 && <p>暂无附件。</p>}
      {displayed?.map(file => <div className="archive-file" key={file.id}>
        <span>{file.name} · {Math.ceil(file.size / 1024)} KiB</span>{fileActions(file)}
      </div>)}
    </>}
  </section>;
}
