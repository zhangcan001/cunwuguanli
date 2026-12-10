import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { mkdir, writeFile, cp } from "node:fs/promises";
import { createServer } from "node:net";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
const { chromium } = createRequire(import.meta.url)(process.env.VILLAGE_PLAYWRIGHT_PACKAGE ?? "playwright");
const exe=resolve(process.argv[2]);
assert.match(exe, /fixture-[^\\/]+\.exe$/i, "Use a p0-fixture executable, not the live application");
const root=resolve(process.argv[3]);
assert.match(root, /\\Temp\\village-perf-\d+/i);
const phase=process.argv[4];
assert(["seed","before","after"].includes(phase), "Choose seed, before, or after");
const data=join(root,phase==="seed"?"synthetic-only":phase);
await mkdir(data, {recursive:true});
const boot=async (profile) => {
 const socket=createServer();
 await new Promise((ok,fail)=>socket.once("error",fail).listen(0,"127.0.0.1",ok));
 const {port}=socket.address();
 await new Promise(ok=>socket.close(ok));
 const endpoint="http://127.0.0.1:"+port;
 const start=performance.now();
 const child=spawn(exe,[],{windowsHide:true,stdio:"ignore",env:{...process.env,VILLAGE_P0_DATA_DIR:data,
 WEBVIEW2_USER_DATA_FOLDER:join(root,"profile-"+profile), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
 "--remote-debugging-address=127.0.0.1 --remote-debugging-port="+port+" --no-proxy-server --disable-background-networking"}});
 for (let i=0; i<200; i++) {
   assert.equal(child.exitCode,null,"desktop process exited");
   if(await fetch(endpoint+"/json/version").then(r=>r.ok).catch(()=>false))break;
   await wait(100);
 }
 const browser=await chromium.connectOverCDP(endpoint);
 const context=browser.contexts()[0];
 const page=context.pages()[0]??await context.waitForEvent("page");
 const native=await page.getByText("数据库已打开",{exact:true}).waitFor({timeout:20000}).then(()=>Math.round(performance.now()-start));
 const actual=await page.evaluate(()=>window.__TAURI_INTERNALS__.invoke("system_settings"));
 assert.equal(resolve(actual.dataDirectory).toLowerCase(),data.toLowerCase());
 return {browser,page,child,native};
};
const close=async({browser,child})=>{
 try {
 execFileSync("powershell.exe",["-NoProfile","-Command","(Get-Process -Id "+child.pid+").CloseMainWindow() | Out-Null"],{windowsHide:true,stdio:"ignore"});
 for(let i=0;i<35&&child.exitCode===null;i++) await wait(100);
 }finally{if(child.exitCode===null)child.kill();await browser.close().catch(()=>{});}
};

const current=await boot(phase);
const {page}=current;
try {
 if(phase==="seed"){
  await page.evaluate(async()=>{
   const inv=window.__TAURI_INTERNALS__.invoke;
   await inv("system_backup_schedule",{automatic:false,time:"02:00",retention:30});
   const snapshot=await inv("system_dashboard");
   if(!snapshot.totals.residents) {
    const input={gender:"unknown",birthDate:"1987-01-02",status:"active",registeredAddress:"",currentAddress:"",hukouType:"",hukouStatus:"",residenceStatus:"",educationLevel:"",occupation:"",remarks:""};
    for(let i=1;i<=1389;i++) await inv("resident_save",{id:null,input:{...input,name:"合成性能测试"+String(i).padStart(4,"0")}});
   }
   if(!snapshot.totals.households) {
    const people=[];
    for(let page=0;page<45;page++){
     const result=await inv("archive_list",{kind:"residents",query:"",status:"",page});
     people.push(...result.rows.map(row=>row.id));
    }
    if(people.length!==1125)throw Error("seed listing did not return expected residents");
    let start=0;
    for(let i=1;i<=334;i++){
     const number=String(i).padStart(4,"0");
     const id=await inv("household_save",{id:null,input:{number:"SYN-"+number,name:"合成家庭"+number,address:"合成地址",remarks:""}});
     const size=i<=122?4:3;
     const source=people.slice(start,start+size).map((residentId, index)=>({residentId,relationship:index?"other":"head",head:index===0}));
     start+=size;
     await inv("family_change",{data:{kind:"adjust",sourceId:id,source,target:[],expectedSource:[],expectedTarget:[],remarks:""}});
    }
   }
   const first=await inv("archive_list",{kind:"residents",query:"",status:"",page:0});
   const files=await inv("archive_file_list",{kind:"residents",owner:first.rows[0].id});
   if(!files.length) {
     const bytes=btoa("a".repeat(850_000));
     for(let i=0;i<10;i++)await inv("archive_file",{kind:"residents",owner:first.rows[0].id,name:"synthetic-"+i+".txt",data:bytes});
   }
  });
  console.log("seed ready: 1389 synthetic residents, 334 households, 1124 current links, 10 synthetic attachments");
 }else{
  const result={nativeMs:current.native};
  const display={residents:"合成性能测试0001",households:"合成家庭0001"};
  const meta=await page.evaluate(()=>window.__TAURI_INTERNALS__.invoke("system_dashboard"));
  assert.equal(meta.totals.residents,1389);
  assert.equal(meta.totals.households,334);
  async function openList(kind,backup) {
   await page.evaluate(()=>{location.hash="#/";});
   await page.getByText("数据库已打开",{exact:true}).waitFor();
   if(backup) {
    await page.evaluate(()=>{
     window.perfBackupDone=false;
     window.perfBackupStart=performance.now();
     window.perfBackup=window.__TAURI_INTERNALS__.invoke("system_backup_now").then(result=>{
      window.perfBackupDone=true;
      return {ms:Math.round(performance.now()-window.perfBackupStart),count:result.verified.attachments};
     });
    });
    await wait(20);
   }
   await page.evaluate(kind=>{
    window.perfListStart=performance.now();
    const nav=document.querySelector(".sidebar");
    const item=Array.from(nav.querySelectorAll("a")).find(a=>a.getAttribute("href")?.endsWith("#/"+kind));
    if(!item)throw Error("sidebar entry absent");
    item.click();
   },kind);
   await page.getByText(display[kind],{exact:true}).waitFor();
   const measured=await page.evaluate(()=>({ms:Math.round(performance.now()-window.perfListStart),
     visibleBeforeBackup:!window.perfBackupDone}));
   assert.equal(await page.locator(".archive-table tbody tr").count().catch(()=>0)>0 ||
     await page.getByRole("row").count()>1,true,"the list rendered actual rows");
   if(!backup) delete measured.visibleBeforeBackup;
   if(backup) {
    measured.backup=await page.evaluate(()=>window.perfBackup);
    assert.equal(measured.backup.count,10);
   }
   return measured;
  }
  for(const kind of Object.keys(display)) {
    result[kind]={normal:await openList(kind,false),overlap:await openList(kind,true)};
  }
  console.log(JSON.stringify(result));
  await writeFile(join(root,phase+"-pages.json"),JSON.stringify(result,null,2));
  if(phase==="after"){
   for(const kind of Object.keys(display)){
    const row=result[kind].overlap;
    assert(row.visibleBeforeBackup,kind+" list waited for backup");
    assert(row.ms<row.backup.ms*.65,kind+" list still spent most of its time waiting for backup");
   }
  }
 }
}finally{await close(current);}
if(phase==="seed"){
 for(const dest of ["before","after"])await cp(data,join(root,dest),{recursive:true,force:false,errorOnExist:true});
}
