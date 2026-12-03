import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

export async function verifyAllImports(run, artifacts) {
const sets=[["civil-affairs","民政对象",[["civil_affairs_cases","个人档案|对象类别|政策或项目|认定状态","ALL-R1|合成测试帮扶|合成补助|有效"],["civil_affairs_reviews","民政对象|复核日期|复核结果","@civil_affairs_cases|2026-03-01|已复核"],["civil_affairs_support_records","民政对象|帮扶类型|帮扶日期|补助金额（元）","@civil_affairs_cases|服务|2026-03-02|20.05"]]],["party","党员管理",[["party_branches","支部编号|支部名称|支部状态","ALL-P|合成支部|正常"],["party_profiles","个人档案|党员编号|所属支部|组织状态","ALL-R1|000001|ALL-P|正式党员"],["party_fee_records","个人档案|年度|月份|应缴（元）|实缴（元）|缴费日期","ALL-R1|2026|3|10.25|5.15|2026-03-03"],["party_activities","活动名称|活动类型|活动日期","合成党建|学习|2026-03-03"],["party_activity_members","党建活动|个人档案|参与状态","@party_activities|ALL-R1|已参加"]]],["women","妇联工作",[["women_org_members","个人档案|职务|任期开始|任期状态","ALL-R1|委员|2024-01-01|在任"],["women_service_records","家庭档案|服务类别|服务日期|服务状态|必要办理说明","ALL-H1|关爱|2026-03-04|已完成|合成不应出现在普通列表"],["women_activities","活动名称|活动类型|活动日期","合成妇联活动|宣讲|2026-03-03"],["women_activity_members","妇联活动|个人档案|参与状态","@women_activities|ALL-R1|已参加"]]],["voters","选民管理",[["election_batches","届次编号|选举届次|选举类型|届次状态","ALL-V|合成届次|合成选举|登记中"],["voter_registrations","所属届次|个人档案|资格状态|登记状态|登记日期","ALL-V|ALL-R1|具备资格|已登记|2026-03-01"],["voter_review_records","选民登记|办理类型|办理日期|异议或核实内容","@voter_registrations|异议处理|2026-03-05|合成异议信息"]]],["family-health","计生卫生",[["family_service_records","家庭档案|服务类别|服务日期|服务状态","ALL-H1|村级业务|2026-03-03|进行中"],["health_service_records","个人档案|服务类别|服务日期|村级服务结果|下次随访|服务状态","ALL-R1|卫生宣教|2026-03-03|合成村级服务|2026-04-04|已完成"]]],["collections","收缴管理",[["collection_projects","项目名称|年度|主体类型|默认应缴（元）|项目状态","合成收缴|2026|家庭|100.05|进行中"],["collection_records","收缴项目|家庭档案|实缴（元）|缴费日期|收据号","@collection_projects|ALL-H1|33.37|2026-03-04|ALL-REC"]]],["land","土地管理",[["land_parcels","地块编号|地块名称|地块位置|土地类型|面积（㎡）|地块状态","00041|合成北地|合成村北|耕地|12.345|在册"],["land_contracts","合同编号|所属地块|合同类型|家庭档案|合同开始|合同截止|合同金额（元）|合同状态","ALL-TD|00041|流转|ALL-H1|2026-01-01|2028-09-10|100.03|履行中"],["homestead_records","宅基地编号|个人档案|宅基地位置|面积（㎡）|宅基地状态","ALL-ZD|ALL-R1|合成住址|5.001|在册"]]],["collective","集体三资",[["collective_fund_records","发生日期|收支方向|收支类别|收支摘要|金额（元）|凭证号|经办人档案","2026-02-01|收入|租金|合成会计凭证|230.99|000001|ALL-R1"],["collective_assets","资产编号|资产名称|资产类型|资产原值（元）|资产状态","ALL-ZC|合成设备|设备|9520.25|在册"],["collective_resources","资源编号|资源名称|资源类型|数量|数量单位|资源状态","ALL-ZY|合成材料|材料|7.050|吨|在册"],["collective_contracts","合同编号|合同名称|合同类型|合同对方|合同金额（元）|合同开始|合同状态","ALL-HT|合成租用合同|租赁|合成经营户|200.03|2026-01-01|履行中"],["collective_contract_links","三资合同|关联资产","ALL-HT|ALL-ZC"]]],["governance","村务治理",[["governance_areas","区域编号|区域名称|责任人档案|区域状态","ALL-QY|合成巡查范围|ALL-R1|在册"],["governance_events","事件编号|事件标题|事件类别|责任区域|受理日期|办理状态|事件说明","ALL-SJ|合成村务事项|道路维护|ALL-QY|2026-02-01|进行中|合成事件说明"],["governance_event_updates","关联事件|处理日期|处理环节|处理记录","ALL-SJ|2026-02-02|现场核查|合成处理记录"],["visit_records","家庭档案|走访日期|走访人档案|走访内容","ALL-H1|2026-02-02|ALL-R1|合成走访详情"],["mediation_cases","调解编号|来源事件|纠纷类别|受理日期|纠纷说明|计划回访日期|调解状态","ALL-TJ|ALL-SJ|合成财产纠纷|2026-02-02|合成纠纷说明|2026-02-28|进行中"],["mediation_participants","调解案件|外部参与人|参与角色","ALL-TJ|合成外部参与者|参与人"],["mediation_actions","调解案件|处理日期|调解或回访类型|过程记录","ALL-TJ|2026-02-28|回访|合成回访记录"]]],["meetings","村务会议及公开",[["meeting_records","会议编号|会议名称|会议类型|会议日期|会议议题|会议内容|会议结论|会议状态","ALL-HY|合成会议|办公会议|2026-02-28|设施维护|合成会议内容|合成会议结论|已召开"],["meeting_participants","所属会议|个人档案|参会角色","ALL-HY|ALL-R1|主持"],["public_records","公开编号|公开标题|公开类别|来源会议|公开日期|公开内容|公开状态","ALL-GK|合成公开材料|村务|ALL-HY|2026-03-01|合成公布文本|已公开"]]]];
const files=join(artifacts,"合成导入样表");
await mkdir(files,{recursive:true});
const tests=[], ids={};
const call=(page,command,args={})=>page.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
const nav=(page,name)=>page.getByRole("navigation",{name:"业务导航"}).getByRole("link",{name,exact:true});
const btn=(page,name)=>page.getByRole("button",{name,exact:true});
const csv=(keys,values)=>"\ufeff"+[keys,values].map(line=>line.map(v=>'"'+v.replaceAll('"','""')+'"').join(",")).join("\n")+"\n";
async function fixture(name,headers,values) {
 const path=join(files,name+".csv"), content=csv(headers.split("|"),values);
 await writeFile(path,content);return path;
}
async function population(page,target,name,headers,values) {
 await nav(page,"Excel 导入导出").click();
  await btn(page,"导入表格").click();
 await page.getByLabel("档案类型").selectOption(target);
 const path=await fixture(name,headers,values);
 await page.getByLabel("源表格").setInputFiles(path);
 await btn(page,"生成预览").click();
 await page.getByRole("table",{name:"预览结果",exact:true}).getByText("新增",{exact:true}).waitFor();
 await btn(page,"确认导入").click();await page.getByText("已导入：新增 1 条，更新 0 条。",{exact:true}).waitFor();
}
await run("all business table imports",async (context,page)=>{
 const outside=[];
 await context.route(/^https?:\/\/(?!tauri\.localhost(?:\/|$)|ipc\.localhost(?:\/|$))/,r=>{outside.push(r.request().url());return r.abort();});
 await population(page,"residents","村民档案","档案编号|登记姓名|性别|现住址",["ALL-R1","全业务合成村民","女","合成村上街"]);
 await population(page,"households","家庭档案","家庭编号|家庭名称|家庭地址",["ALL-H1","全业务合成家庭","合成村下街"]);
 await population(page,"household_members","家庭成员关系","家庭编号|个人档案编号|与户主关系",["ALL-H1","ALL-R1","户主"]);
 await call(page,"specialty_category_save",{code:"all_test",name:"合成测试帮扶",enabled:true});
 for(const [index,[module,name,cases]] of sets.entries()) {
  await nav(page,name).click();
  const tabs=await call(page,"specialty_tabs",{module});
  assert.deepEqual(tabs.map(t=>t.key).sort(),cases.map(c=>c[0]).sort(),name);
  for(const [key,headers,value] of cases){
   const label=tabs.find(t=>t.key===key).label;
   const collective=index>=6;
   const values=value.split("|").map(v=>v.startsWith("@")?ids[v.slice(1)]:v);
   assert(values.every(v=>typeof v==="string"),key);
   const src=await fixture(key,headers,values);
   await btn(page,label).click();await btn(page,"批量导入").click();
   const dialog=page.getByRole("dialog",{name:label+"批量导入",exact:true});
   const alert=dialog.getByRole("alert");
   const confirm=btn(dialog,collective?"确认导入":"确认专项导入");
   await dialog.getByLabel(collective?"集体事务源表格":"专项源表格").setInputFiles(src);
   await btn(dialog,collective?"生成导入预览":"生成专项预览").click();
   await confirm.or(alert).first().waitFor();
   if(await alert.count())throw Error(key+": "+await alert.innerText());
   if(await confirm.isDisabled())throw Error(key+": "+await dialog.locator(".special-transfer-section").first().innerText());
   await dialog.getByText("新增 1 · 更新 0 · 无变化 0 · 异常 0",{exact:true}).waitFor();
   await confirm.click();
   await dialog.getByText("批次已导入。",{exact:true}).or(alert).first().waitFor();
   if(await alert.count())throw Error(key+": "+await alert.innerText());
   await dialog.getByRole("row").filter({hasText:key+".csv"}).getByText("已提交",{exact:true}).waitFor();
   await btn(dialog,"关闭").click();
   await page.getByRole("table",{name:label+"列表",exact:true}).getByRole("button",{name:"查看",exact:true}).waitFor();
   const data=await call(page,"specialty_list",{table:key,filter:{},offset:0});
   assert.equal(data.total,1,key);ids[key]=data.rows[0].id;
   tests.push({module:name,tab:label,table:key,imported:1,reopened:false});
   console.log("PASS import: "+name+" / "+label);
  }
 }
  const backup=await call(page,"system_backup_now",{password:null});
 const restored=await call(page,"system_backup_file",{key:backup.id,apply:true,confirmed:true,password:null});
 assert(restored && restored.schema===3);
 assert.deepEqual(outside,[]);
});
await run("all imported records reopen",async (_,page)=>{
 for(const [name,text] of [["村民档案","全业务合成村民"],["家庭档案","全业务合成家庭"]]){
  await nav(page,name).click();await page.getByText(text,{exact:true}).waitFor();
 }
 for(const test of tests){
  const before=await call(page,"specialty_list",{table:test.table,filter:{},offset:0});
  assert.equal(before.total,1,test.table);assert.equal(before.rows[0].id,ids[test.table]);
  const detail=await call(page,"specialty_detail",{table:test.table,record:ids[test.table]});
  assert.equal(detail.archived,false,test.table);test.reopened=true;
 }
 await nav(page,"Excel 导入导出").click();
 await btn(page,"导入表格").click();
 await page.getByLabel("档案类型").selectOption("residents");
 await page.getByLabel("源表格").setInputFiles(join(files,"村民档案.csv"));
 await btn(page,"生成预览").click();
 await page.getByRole("table",{name:"预览结果",exact:true}).getByText("无变化",{exact:true}).waitFor();
 assert(await btn(page,"确认导入").isDisabled());
 const bill=await call(page,"specialty_detail",{table:"collection_records",record:ids.collection_records});
 assert.equal((await call(page,"specialty_list",{table:"collection_records",filter:{},offset:0})).rows[0].values.unpaid_cents,"66.68");
 assert.equal(bill.values.paid_cents,"33.37");
 const names=await call(page,"specialty_print_preview",{table:"election_batches",record:ids.election_batches});
 assert(names.rows.some(row=>row.includes("全业务合成村民")));
});
await writeFile(join(artifacts,"全业务试导结果.json"),JSON.stringify({populationFiles:2,householdMembershipFiles:1,restoredAndReimported:true,businessTables:tests.length,tests},null,2));
console.log("PASS: "+tests.length+" business tables, two population files; all reopened after backup restoration");

}
