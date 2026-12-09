import { goModule } from "../p0/module-nav.mjs";
import assert from "node:assert/strict";
import {join} from "node:path";

function call(page,command,args={}) {
  return page.evaluate(([command,args])=>window.__TAURI_INTERNALS__.invoke(command,args),[command,args]);
}
const btn=(page,name)=>page.getByRole("button",{name,exact:true});
export async function verifyP11(run,session) {
  let person, visit;
  const data=join(session,"p11-closed-loop");
  await run("P11 source identity, actual timeline, statistics and attachment recovery",async (_,page)=>{
    person=await call(page,"resident_save",{id:null,input:{number:"P11-LOOP",name:"合成闭环村民",gender:"unknown",birthDate:"",
      status:"active",registeredAddress:"",currentAddress:"",hukouType:"",hukouStatus:"",residenceStatus:"",
      educationLevel:"",occupation:"",remarks:"",idNumber:null,phone:null,eventType:null,eventDate:null}});
    await goModule(page, "村民档案");
    await page.getByRole("link",{name:"合成闭环村民",exact:true}).click();
    await btn(page,"档案动态").click();
    const timeline=page.getByRole("region",{name:"综合业务时间轴"});
    await timeline.getByText("从档案办理业务",{exact:true}).click();
    await timeline.getByRole("link",{name:"走访记录",exact:true}).click();
    const form=page.getByRole("dialog",{name:"新增走访记录",exact:true});
    await form.getByText("合成闭环村民 · P11-LOOP",{exact:true}).waitFor();
    assert.equal((await call(page,"specialty_list",{table:"visit_records",filter:{},offset:0})).total,0);
    await form.getByLabel("走访日期").fill("2026-03-05");
    await form.getByLabel("外部走访人").fill("合成走访者");
    await form.getByLabel("走访内容").fill("隔离业务内容不应出现在个人档案时间轴");
    await btn(form,"保存记录").click();
    await page.getByText("记录已保存。",{exact:true}).waitFor();
    const list=await call(page,"specialty_list",{table:"visit_records",filter:{},offset:0});
    assert.equal(list.total,1);
    visit=list.rows[0].id;
    const saved=await call(page,"specialty_detail",{table:"visit_records",record:visit});
    assert.equal(saved.values.resident_id,person);
    await page.getByRole("link",{name:"返回来源档案",exact:true}).click();
    await btn(page,"档案动态").click();
    await timeline.getByRole("link",{name:"走访登记",exact:true}).waitFor();
    assert(!await timeline.getByText("隔离业务内容不应出现在个人档案时间轴").count());
    await timeline.getByRole("link",{name:"走访登记",exact:true}).click();
    await page.getByRole("dialog",{name:"走访记录详情",exact:true}).waitFor();
    await btn(page,"关闭").click();
    await goModule(page, "查询统计");
    await page.getByRole("table",{name:"统计结果",exact:true}).getByRole("button",{name:"正常",exact:true}).click();
    const drill=page.getByRole("region",{name:"统计原始记录"});
    assert((await drill.getByRole("link",{name:"原始记录 1",exact:true}).getAttribute("href")).endsWith("/residents?record="+person));
    await goModule(page, "村级工程项目");
    await btn(page,"新建项目档案").click();
    const projectForm=page.getByRole("dialog");
    await projectForm.getByLabel(/^项目名称/).fill("P11 合成工程");
    await projectForm.getByLabel(/^项目金额/).fill("159.08");
    await btn(projectForm,"保存记录").click();
    const project=page.locator(".workbench-record-detail");
    await project.getByRole("heading",{name:"项目资料",exact:true}).waitFor();
    const original=Buffer.from("P11 synthetic attachment");
    await project.getByLabel(/选择归档资料/).setInputFiles({name:"p11-synthetic.txt",mimeType:"text/plain",buffer:original});
    await project.getByRole("button",{name:"作废资料 p11-synthetic.txt",exact:true}).click();
    await btn(project,"确认作废").click();
    await btn(project,"查看已作废资料").click();
    await btn(project,"恢复 p11-synthetic.txt").click();
    await btn(project,"确认恢复资料").click();
    await project.getByText("已恢复资料。",{exact:true}).waitFor();
    await btn(project,"返回有效资料").click();
    await project.getByText("p11-synthetic.txt · 1 KiB",{exact:true}).waitFor();
    await btn(project,"返回项目列表").click();
    const snapshot=await call(page,"system_backup_now",{password:null});
    const restored=await call(page,"system_backup_file",{key:snapshot.id,apply:true,confirmed:true,password:null});
    assert.equal(restored.schema,3);
  },{data});
  await run("P11 restore and reopen",async (_,page)=>{
    const rows=await call(page,"archive_timeline",{kind:"residents",id:person,category:"governance",page:0});
    assert(rows.rows.some(row=>row.id.endsWith(visit)));
    await goModule(page, "村级工程项目");
    await page.getByText("P11 合成工程",{exact:true}).waitFor();
    await btn(page,"查看").click();
    await page.getByText("p11-synthetic.txt · 1 KiB",{exact:true}).waitFor();
  },{data});
  console.log("P11: source identity prefill and verified write, masked timeline, statistics drill-down, attachment void and restore, backup/restart");
}
