import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifyWorkflowAudit(run, artifacts, session) {

const call=(page,command,args={})=>page.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
const nav=(page,name)=>page.getByRole("navigation",{name:"业务导航"}).getByRole("link",{name,exact:true});
const btn=(page,name)=>page.getByRole("button",{name,exact:true});
const evidence={};
await run("edge-case business audit",async (_,page)=>{
 await nav(page,"集体三资").click();
 const funds="collective_fund_records";
 for(const amount of ["100.00","120.00"]){
  const filename="合成凭证-"+amount+".csv";
  await btn(page,"资金收支").click();await btn(page,"批量导入").click();
  const dialog=page.getByRole("dialog",{name:"资金收支批量导入",exact:true});
  const csv="发生日期,收支方向,收支类别,收支摘要,金额（元）,凭证号\n2026-03-06,收入,测试租金,合成更正示例,"+amount+",SYN-AUDIT-001\n";
  await dialog.getByLabel("集体事务源表格").setInputFiles({name:filename,mimeType:"text/csv",buffer:Buffer.from(csv)});
  await btn(dialog,"生成导入预览").click();
  if(amount==="100.00"){
   await dialog.getByText("新增 1 · 更新 0 · 无变化 0 · 异常 0",{exact:true}).waitFor();
   await btn(dialog,"确认导入").click();
   await dialog.getByText("批次已导入。",{exact:true}).waitFor();
  } else {
   await dialog.getByText(/同日同方向已有此凭证号/).waitFor();
   assert(await btn(dialog,"确认导入").isDisabled());
  }
  await btn(dialog,"关闭").click();
 }
 const result=await call(page,"specialty_list",{table:funds,filter:{query:"SYN-AUDIT-001"},offset:0});
 assert.equal(result.total,1);assert(result.totals.some(([,n])=>n==="100.00"));
 const oldId=result.rows[0].id;
 const correction="记录编号,金额（元）\n"+oldId+",120.00\n";
 await btn(page,"批量导入").click();
 const fundsDialog=page.getByRole("dialog",{name:"资金收支批量导入",exact:true});
 await fundsDialog.getByLabel("集体事务源表格").setInputFiles({name:"合成更正.csv",mimeType:"text/csv",buffer:Buffer.from(correction)});
 await btn(fundsDialog,"生成导入预览").click();
 await fundsDialog.getByText("新增 0 · 更新 1 · 无变化 0 · 异常 0",{exact:true}).waitFor();
 await btn(fundsDialog,"确认导入").click();await fundsDialog.getByText("批次已导入。",{exact:true}).waitFor();
 await btn(fundsDialog,"关闭").click();
 const updated=await call(page,"specialty_list",{table:funds,filter:{query:"SYN-AUDIT-001"},offset:0});
 assert.equal(updated.total,1);assert.equal(updated.rows[0].id,oldId);assert(updated.totals.some(([,n])=>n==="120.00"));
 evidence.sameVoucher={blockedDuplicate:true,updatedInPlace:true,total:"120.00"};
 console.log("same voucher duplicate blocked; verified correction to 120.00 on original row");
 const person={number:"AUDIT-RES",name:"合成生效日期测试",status:"active",gender:"unknown",birthDate:"1980-02-01",registeredAddress:"",currentAddress:"",hukouType:"",hukouStatus:"",residenceStatus:"",educationLevel:"",occupation:"",remarks:""};
 const id=await call(page,"resident_save",{id:null,input:person});
 await call(page,"resident_save",{id,input:{...person,status:"moved_out",eventDate:"2026-03-01"}});
 await assert.rejects(call(page,"resident_save",{id,input:{...person,status:"active",eventDate:"2026-02-01"}}),/最近一次人口状态变动/);
 const detail=await call(page,"resident_detail",{id});
 const transitions=detail.history.filter(entry=>["move_out","move_in"].includes(entry[1]));
 assert.equal(detail.status,"moved_out");assert.deepEqual(transitions.map(r=>r.slice(0,2)),[["2026-03-01","move_out"]]);
 evidence.timeline={blockedBackdating:true,unchangedStatus:detail.status};
 console.log("backdated conflicting status blocked; history unchanged");
 const pub=await call(page,"specialty_save",{table:"public_records",row:null,values:{public_no:"AUD-D01",title:"合成未公开草稿",category:"合成",content:"仅为合成草稿正文",status:"draft"}});
 await nav(page,"村务会议及公开").click();await btn(page,"村务公开").click();
 const row=page.getByRole("row").filter({hasText:"合成未公开草稿"});
 await btn(row,"查看").click();
 const preview=page.getByRole("dialog",{name:"村务公开详情",exact:true});
 await preview.getByText("草稿尚未确认，不能作为公开材料打印。",{exact:true}).waitFor();
 assert.equal(await btn(preview,"打印公开材料").count(),0);
 await assert.rejects(call(page,"specialty_print_preview",{table:"public_records",record:pub}),/不能作为公开材料打印/);
 evidence.draft={blockedByUi:true,blockedByBackend:true,actualPrintSent:false};
 await btn(preview,"关闭").click();
 console.log("draft printing blocked at UI and backend");
}, { data: join(session, "workflow-audit") });
await writeFile(join(artifacts,"workflow-audit-results.json"),JSON.stringify(evidence,null,2));

}
