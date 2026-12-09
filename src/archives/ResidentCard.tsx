import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { encodeFile } from "../localFiles";
import { errorText, label } from "./model";
import type { Residence } from "./model";

const maxPhoto = 8 * 1024 * 1024;
const portraitName = /^本人照片-\d{13}\.(?:jpg|png)$/;
type PhotoFile = { id: string; name: string; size: number };

function photoType(data: string) {
  if (data.startsWith("/9j/")) return { mime: "image/jpeg", extension: "jpg" };
  if (data.startsWith("iVBORw0KGgo")) return { mime: "image/png", extension: "png" };
}

function maskedIdentity(mask: string | null) {
  const end = mask?.match(/\d{3}[\dXx]$/)?.[0];
  return end ? "•••• •••• •••• " + end : mask ? "已隐藏" : "—";
}

function ResidentPortrait({ owner, gender, onSaved }: { owner: string; gender: string; onSaved: () => void }) {
  const [photo, setPhoto] = useState("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const picker = useRef<HTMLInputElement>(null);
  const kind = "residents";
  const variant = gender === "male" || gender === "female" ? gender : "neutral";

  useEffect(() => {
    let active = true;
    async function readPhoto() {
      try {
        const files = await invoke<PhotoFile[]>("archive_file_list", { kind, owner });
        const latest = files.filter(({ name }) => portraitName.test(name))
          .sort((a, b) => b.name.localeCompare(a.name))[0];
        if (!active || !latest) return;
        if (latest.size > maxPhoto) throw "本人照片超出大小限制，暂用默认头像。";
        const data = await invoke<string>("archive_file_read", { kind, owner, id: latest.id });
        const format = photoType(data);
        if (!format) throw "本人照片格式不可用，暂用默认头像。";
        if (active) setPhoto("data:" + format.mime + ";base64," + data);
      } catch {
        if (active) setError("未能加载本人照片，暂用默认头像。");
      } finally {
        if (active) setLoading(false);
      }
    }
    void readPhoto();
    return () => { active = false; };
  }, [owner]);

  async function upload(file: File) {
    setError(""); setMessage("");
    if (file.size === 0 || file.size > maxPhoto) {
      setError("请选择 8 MiB 以内的 JPG 或 PNG 照片。");
      return;
    }
    setSaving(true);
    try {
      const data = await encodeFile(file);
      const format = photoType(data);
      if (!format) throw "请选择 JPG 或 PNG 照片。";
      const src = "data:" + format.mime + ";base64," + data;
      const decoder = new Image();
      decoder.src = src;
      await decoder.decode().catch(() => { throw "照片无法显示，请检查文件后重选。"; });
      await invoke("archive_file", { kind, owner, name: "本人照片-" + Date.now() + "." + format.extension, data });
      setPhoto(src);
      setMessage("本人照片已保存。");
      onSaved();
    } catch (e) { setError(errorText(e)); }
    finally { setSaving(false); }
  }

  return <figure className="resident-portrait">
    {photo ? <img className="resident-portrait-picture" src={photo} alt="档案本人照片"
      onError={() => { setPhoto(""); setError("本人照片无法显示，暂用默认头像。"); }} />
      : <div className={"resident-portrait-picture resident-portrait-" + variant}
        role="img" aria-label="默认头像，非本人照片">
        {variant === "neutral" && <svg viewBox="0 0 96 114" aria-hidden="true">
          <circle cx="48" cy="38" r="20" /><path d="M12,95 C12,54 84,54 84,95 Z" />
        </svg>}
      </div>}
    <figcaption className={photo ? "" : "resident-default-label"}>{photo ? "本人照片" : "默认头像 · 非本人"}</figcaption>
    <input ref={picker} type="file" accept=".jpg,.jpeg,.png" aria-label="选择本人照片" hidden
      onChange={(e) => {
        const file = e.target.files?.[0];
        e.target.value = "";
        if (file) void upload(file);
      }} />
    <button type="button" className="resident-photo-button" disabled={saving || loading}
      onClick={() => picker.current?.click()}>{saving ? "正在保存…" : photo ? "更换本人照片" : "上传本人照片"}</button>
    {message && <small role="status">{message}</small>}
    {error && <small className="archive-error" role="alert">{error}</small>}
  </figure>;
}

export function ResidentCard({ person, owner, onPhotoSaved }: { person: Residence; owner: string; onPhotoSaved: () => void }) {
  return <section className="resident-card" aria-labelledby="resident-card-name">
    <div className="resident-card-main">
      <div className="resident-card-info">
        <p className="resident-card-tag">村民信息</p>
        <div className="resident-card-name-row">
          <h2 id="resident-card-name">{person.name}</h2>
          {person.partyBadge && (
            <span className="resident-party-badge" title={person.partyBadge === "listed" ? "来源：党员名册；组织状态待核实" : "来源：党员档案"}>
              <svg viewBox="0 0 20 20" aria-hidden="true" focusable="false">
                <circle cx="10" cy="10" r="9" fill="#bc8b28" stroke="#a77719" strokeWidth=".6" />
                <path fill="#fff6dc" d="M10 4.4l1.63 3.34 3.69.52-2.65 2.59.62 3.67L10 12.79l-3.29 1.73.62-3.67-2.65-2.59 3.69-.52z" />
              </svg>
              党员
            </span>
          )}
        </div>
        <dl className="resident-card-fields">
          <div><dt>性别</dt><dd>{label(person.gender)}</dd></div>
          <div><dt>出生日期</dt><dd>{person.birthDate || "—"}</dd></div>
          <div><dt>户籍地址</dt><dd>{person.registeredAddress || "—"}</dd></div>
          <div><dt>身份证号</dt><dd>{maskedIdentity(person.idMask)}</dd></div>
          <div><dt>人口状态</dt><dd>{label(person.status)}</dd></div>
        </dl>
        {person.identityReview && <p className="resident-review">身份证信息待人工复核，请在编辑档案中核对和更正。</p>}
      </div>
      <ResidentPortrait owner={owner} gender={person.gender} onSaved={onPhotoSaved} />
    </div>
    <div className="resident-card-no"><span>档案编号</span><strong>{person.number}</strong><span>内部编号</span></div>
  </section>;
}
