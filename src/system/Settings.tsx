import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useLocation } from "react-router-dom";
import { Feedback, OfficePage, useAction } from "../office/OfficeComponents";
import type { Settings, Status } from "./model";
import { useEditProtection } from "../EditProtection";

type Category={code:string;name:string;enabled:boolean};

function Dictionaries(){
  const [values,setValues]=useState<Category[]>();
  const [code,setCode]=useState("");
  const [name,setName]=useState("");
  const [enabled,setEnabled]=useState(true);
  const action=useAction();
  useEffect(()=>{
    let current=true;
    invoke<Category[]>("specialty_categories").then(rows=>{if(current)setValues(rows);})
      .catch(()=>{if(current)action.setError("无法读取数据字典。");});
    return()=>{current=false;};
  },[]);
  return <section className="archive-panel panel system-panel">
    <h2>数据字典</h2>
    <p className="special-muted">民政对象类别用于建档、导入和统计。停用后，历史记录仍可显示该类别。</p>
    <form className="special-form-grid" onSubmit={e=>{e.preventDefault();void action.run(async()=>{
      setValues(await invoke<Category[]>("specialty_category_save",{code,name,enabled}));
      setCode("");setName("");setEnabled(true);
    },"字典已保存。");}}>
      <label>类别代码<input maxLength={40} required value={code} onChange={e=>setCode(e.target.value)}/></label>
      <label>类别名称<input maxLength={80} required value={name} onChange={e=>setName(e.target.value)}/></label>
      <label className="system-check"><input type="checkbox" checked={enabled} onChange={e=>setEnabled(e.target.checked)}/>允许新建使用</label>
      <button className="archive-primary" disabled={action.busy}>保存字典项</button>
    </form>
    <Feedback error={action.error} message={action.message}/>
    <div className="archive-table"><table aria-label="民政对象类别"><thead><tr><th>类别代码</th><th>类别名称</th><th>状态</th><th>操作</th></tr></thead>
      <tbody>{values?.map(row=><tr key={row.code}><td>{row.code}</td><td>{row.name}</td><td>{row.enabled?"启用":"停用"}</td>
        <td><button type="button" disabled={action.busy} onClick={()=>{setCode(row.code);setName(row.name);setEnabled(row.enabled);}}>编辑</button></td></tr>)}
      {!values?.length&&<tr><td colSpan={4}>{values?"尚无自定义类别。":"正在读取字典…"}</td></tr>}
      </tbody></table></div>
  </section>;
}

export default function SettingsPage(){
  const [status,setStatus]=useState<Status>();
  const [settings,setSettings]=useState<Settings>();
  const action=useAction();
  const hash=useLocation().hash;
  const [section,setSection]=useState(hash==="#shortcuts"?"display":"office");
  const sections=[["office","机构资料"],["display","首页显示"],["print","打印偏好"],["security","数据安全"],["dictionary","数据字典"]];
  const dirty=!!settings&&!!status&&JSON.stringify(settings)!==JSON.stringify(status.settings);
  useEffect(()=>{
    void action.run(async()=>{
      const snapshot=await invoke<Status>("system_settings");
      setStatus(snapshot);setSettings(snapshot.settings);
    });
  },[]);
  useEffect(()=>{
    if(hash==="#shortcuts")setSection("display");
  },[hash]);
  const change=<K extends keyof Settings>(key:K,value:Settings[K])=>{
    setSettings(previous=>previous?{...previous,[key]:value}:previous);
  };

  async function save() {
    if (!settings || action.busy || !dirty) return false;
    let saved = false;
    await action.run(async () => {
      await invoke("system_settings_save",{values:settings});
      setStatus(previous=>previous?{...previous,settings}:previous);
      saved = true;
    }, "系统设置已保存。");
    return saved;
  }
  useEditProtection(dirty, action.busy, save);

  return <OfficePage section="系统管理" title="系统设置" text="按用途设置本机机构资料、首页、打印和数据字典。"
    actions={settings&&status&&<>
      {dirty&&<span className="office-pending" role="status">有未保存的设置</span>}
      <button type="submit" form="system-preferences" className="archive-primary" disabled={action.busy||!dirty}>保存设置</button>
    </>}>
    <Feedback error={action.error} message={action.message}/>
    {settings&&status&&<>
      <div className="office-view-tabs" role="group" aria-label="设置栏目">
        {sections.map(([key,label])=><button key={key} type="button" aria-pressed={section===key}
          onClick={()=>setSection(key)}>{label}</button>)}
      </div>
      <form id="system-preferences" className="office-settings-form" hidden={section==="security"||section==="dictionary"}
        onSubmit={e=>{e.preventDefault();void save();}}>
        <section className="archive-panel panel system-panel office-setting-group" hidden={section!=="office"}>
          <h2>机构资料</h2><fieldset disabled={action.busy} className="special-form-grid">
            <label>村委会名称<input maxLength={100} value={settings.office} onChange={e=>change("office",e.target.value)}/></label>
            <label>所属乡镇<input maxLength={100} value={settings.township} onChange={e=>change("township",e.target.value)}/></label>
            <label>行政区划代码<input inputMode="numeric" maxLength={12} value={settings.region} onChange={e=>change("region",e.target.value)}/></label>
            <label>办公联系电话<input type="tel" maxLength={30} value={settings.phone} onChange={e=>change("phone",e.target.value)}/></label>
            <label className="special-full">办公地址<input maxLength={200} value={settings.address} onChange={e=>change("address",e.target.value)}/></label>
          </fieldset>
        </section>
        <section className="archive-panel panel system-panel office-setting-group" id="shortcuts" hidden={section!=="display"}>
          <h2>首页显示与快捷操作</h2>
          <fieldset disabled={action.busy} className="system-checks">
            <label className="system-check"><input type="checkbox" checked={settings.animation} onChange={e=>change("animation",e.target.checked)}/>太空舱动画</label>
            <label className="system-check"><input type="checkbox" checked={settings.lowPerformance} onChange={e=>change("lowPerformance",e.target.checked)}/>低性能模式</label>
          </fieldset>
          <fieldset disabled={action.busy} className="system-checks">
            <legend>固定到首页</legend>
            {status.shortcuts.map(([key,label])=><label className="system-check" key={key}><input type="checkbox"
              checked={settings.pinned.includes(key)} onChange={e=>change("pinned",e.target.checked?[...settings.pinned,key]:settings.pinned.filter(value=>value!==key))}/>{label}</label>)}
          </fieldset>
        </section>
        <section className="archive-panel panel system-panel office-setting-group" hidden={section!=="print"}>
          <h2>打印偏好</h2><fieldset disabled={action.busy} className="special-form-grid">
            <label>首选打印机<input placeholder="留空时使用 Windows 默认打印机" maxLength={150} value={settings.printer} onChange={e=>change("printer",e.target.value)}/></label>
            <label>默认办公纸张<select value={settings.paper} onChange={e=>change("paper",e.target.value as Settings["paper"])}>
              <option>A4</option><option>A5</option><option>Letter</option>
            </select></label>
          </fieldset>
          <p className="special-muted">业务报表采用所选纸张。Word 和 PDF 文书保留成品版式。实际设备在打印窗口中确认。</p>
        </section>
      </form>
      <section className="archive-panel panel system-panel office-setting-group" hidden={section!=="security"}>
        <h2>本地数据安全</h2>
        <dl className="system-detail"><dt>程序版本</dt><dd>{status.appVersion}</dd><dt>数据库加密</dt><dd>SQLCipher {status.cipherVersion} · 结构版本 {status.schemaVersion}</dd>
          <dt>本地密钥</dt><dd>已使用当前 Windows 用户的 DPAPI 解锁</dd>
          <dt>附件加密</dt><dd>AES-256-GCM</dd><dt>数据目录</dt><dd>{status.dataDirectory}</dd>
          <dt>备份目录</dt><dd>{status.backupDirectory}</dd><dt>临时目录</dt><dd>当前 {status.tempFiles} 项</dd></dl>
      </section>
      <div className="office-setting-group" hidden={section!=="dictionary"}><Dictionaries/></div>
    </>}
  </OfficePage>;
}
