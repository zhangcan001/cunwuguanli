import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { once } from "node:events";
import { join } from "node:path";
import { goModule as go } from "./module-nav.mjs";

const button = (page, name) => page.getByRole("button", { name, exact:true });
const rpc = (page, command, args) =>
  page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
const requestClose = child =>
  execFileSync("powershell.exe", ["-NoProfile", "-Command",
    `(Get-Process -Id ${child.pid}).CloseMainWindow() | Out-Null`],
  { windowsHide:true, stdio:"ignore" });

export async function verifyWorkflow109(run, session) {
  const data = join(session, "workflow-109-data");
  await run("1.0.9 family draft and desktop close", async (_, page, child) => {
    page.setDefaultTimeout(9000);
    await rpc(page,"system_backup_schedule",{automatic:false,time:"02:00",retention:30});
    await rpc(page,"household_save",{id:null,input:{number:"T-H09",name:"合成家庭九号",address:"",remarks:""}});
    await rpc(page,"resident_save",{id:null,input:{name:"合成户主九号",gender:"unknown",birthDate:"",status:"active",
      registeredAddress:"",currentAddress:"",hukouType:"",hukouStatus:"",residenceStatus:"",educationLevel:"",occupation:"",remarks:""}});
    await go(page,"家庭档案");
    const house = page.getByRole("link",{name:"合成家庭九号",exact:true});
    await house.click();
    await button(page,"调整成员").click();
    const note = page.locator(".family-dossier .archive-panel textarea");
    const guard = page.getByRole("dialog",{name:"有未保存的修改",exact:true});
    await note.fill("仅合成草稿");
    await button(page,"返回列表").click();
    await button(guard,"继续编辑").click();
    await guard.waitFor({state:"hidden"});
    await page.getByRole("heading",{name:"合成家庭九号",exact:true}).waitFor();
    assert.equal(await note.inputValue({timeout:5000}),"仅合成草稿");
    await button(page,"返回列表").click();
    await button(guard,"保存并离开").click();
    await page.getByRole("alert").filter({hasText:"成员关系没有变化"}).waitFor();
    assert.equal(await note.inputValue(),"仅合成草稿");
    await page.getByLabel("查找可添加的村民",{exact:true}).fill("合成户主九号");
    await button(page,"查询可选档案").click();
    await page.getByRole("button",{name:/^合成户主九号 ·/}).click();
    await page.getByLabel("合成户主九号与户主的关系").selectOption("head");
    await button(page,"返回列表").click();
    await button(guard,"保存并离开").click();
    await house.click();
    const member = page.getByRole("table",{name:"家庭成员",exact:true}).getByRole("link",{name:"合成户主九号",exact:true});
    await member.waitFor();
    await button(page,"调整成员").click();
    await note.fill("合成放弃");
    await button(page,"取消").click();
    await button(guard,"放弃修改").click();
    await member.waitFor();

    await go(page,"村民档案");
    await button(page,"新增村民").click();
    const name = page.getByLabel("姓名",{exact:true});
    await name.fill("合成关窗保存");
    requestClose(child);
    await button(guard,"继续编辑").click();
    assert.equal(await name.inputValue(),"合成关窗保存");
    requestClose(child);
    await guard.waitFor();
    const exited = once(child,"exit",{signal:AbortSignal.timeout(12000)});
    await button(guard,"保存并离开").click().catch(error => { if (!page.isClosed()) throw error; });
    assert.equal((await exited)[0],0);
    console.log("1.0.9 family draft, invalid save, save/discard and desktop close passed");
  }, {data});

  await run("1.0.9 recovery confirmation survives a busy backup", async (_, page) => {
    page.setDefaultTimeout(15000);
    await go(page,"村民档案");
    await page.getByRole("link",{name:"合成关窗保存",exact:true}).waitFor();
    const residents=await rpc(page,"archive_list",{kind:"residents",query:"合成关窗保存",status:"",page:0});
    for(let i=0;i<3;i++) await rpc(page,"archive_file",{kind:"residents",owner:residents.rows[0].id,
      name:"synthetic-"+i+".txt",data:Buffer.alloc(1048576,65).toString("base64")});
    await rpc(page,"system_backup_now",{password:null});
    await go(page,"数据备份与恢复");
    await page.getByRole("row").filter({hasText:"已校验"}).first().getByRole("button",{name:"恢复",exact:true}).click();
    await button(page,"开始校验").click();
    const preview=page.getByText("备份已校验，尚未恢复。请核对以下信息。",{exact:true});
    await preview.waitFor();
    const confirm=page.getByRole("checkbox",{name:/确认使用这份备份恢复/});
    await confirm.check();
    await page.evaluate(()=>{
      window.workflowBackup = window.__TAURI_INTERNALS__.invoke("system_backup_now",{password:"synthetic-109-portable-password"});
      void window.workflowBackup.catch(()=>undefined);
    });
    await button(page,"确认恢复").click();
    await page.getByText("正在处理另一项备份或恢复，请完成后重试。",{exact:true}).waitFor();
    assert(await preview.isVisible());
    assert(await confirm.isChecked());
    await page.evaluate(()=>window.workflowBackup);
    await button(page,"确认恢复").click();
    await page.getByText("恢复已验证，现有数据保护备份已写入。",{exact:true}).waitFor();
  }, {data});
  console.log("1.0.9: family draft, invalid save, save/discard, desktop close/save and reopen, busy restore/retry passed");
}
