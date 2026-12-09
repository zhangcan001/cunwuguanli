import { goModule } from "../p0/module-nav.mjs";
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFile, lstat, mkdir, mkdtemp, readFile, readdir, realpath, rename, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { basename, dirname, join, relative, resolve, sep } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.VILLAGE_PLAYWRIGHT_PACKAGE ?? "playwright");
const [exeArg, sha, oldArg, artifactArg] = process.argv.slice(2);
assert(exeArg && /^[A-Fa-f0-9]{64}$/.test(sha ?? "") && oldArg && artifactArg,
  "usage: node tests/p7/native-lifecycle.mjs <fixture.exe> <fixture SHA-256> <P5 synthetic data root> <new output directory under .p0>");
const probeRoot = await realpath(resolve(".p0"));
const old = resolve(oldArg);
const out = resolve(artifactArg);
assert.equal(await realpath(old),old, "P5 fixture must not be a junction or symlink");
assert.equal(await realpath(dirname(out)),dirname(out), "output parent must not be a junction");
assert.match(relative(probeRoot,old).split(sep).join("/"), /^p5\/native-[A-Za-z0-9]+\/data$/);
assert.equal(dirname(out),probeRoot, "P7 output must be directly under .p0");
assert.match(basename(out),/^p7-[A-Za-z0-9-]+$/);
const hash = async path => createHash("sha256").update(await readFile(path)).digest("hex");
const fromPath=resolve(exeArg);
assert.equal(await hash(fromPath),sha.toLowerCase(), "fixture hash mismatch");
await mkdir(out);
const root = await mkdtemp(join(out,"portable-"));
const data = join(root,"data");
async function makeArea(name) {
  const path=join(root,name);
  await mkdir(path);
  return path;
}
await makeArea("data");
const sourceHashes = new Map();
for (const area of ["database","attachments"]) {
  const input = join(old,area);
  assert.equal(await realpath(input),input, "P5 subdirectory must be a regular directory");
  await mkdir(join(data,area));
  const names = (await readdir(input)).sort();
  if (area==="database") assert.deepEqual(names,["master.dpapi","village.db"],
    "only a cleanly closed fixture with no sidecars is supported");
  else assert(names.length>=1 && names.every(name=>/^[a-f0-9-]{36}\.vma$/.test(name)));
  for (const name of names) {
    const inputFile=join(input,name);
    assert((await lstat(inputFile)).isFile());
    sourceHashes.set(inputFile,await hash(inputFile));
    await copyFile(inputFile,join(data,area,name));
  }
}
const dataDb = join(data,"database","village.db");
const cipherHeader = async () => {
  const bytes = await readFile(dataDb);
  assert(bytes.length>512);
  assert.notDeepEqual(bytes.subarray(0,16),Buffer.from("SQLite format 3\0"));
};
await cipherHeader();
const program = await makeArea("program");
const retired = await makeArea("retired");
const profile = await makeArea("webview");
const exe = join(program,"village-management.exe");
const outside=[];
async function port() {
  const server=createServer();
  await new Promise((ok,fail)=>server.once("error",fail).listen(0,"127.0.0.1",ok));
  const result=server.address().port;
  await new Promise((ok,fail)=>server.close(err=>err?fail(err):ok()));
  return result;
}
const localRequest = /^https?:\/\/(tauri\.localhost|ipc\.localhost)(\/|$)/;
async function run(label, action) {
  const debug=await port();
  const endpoint="http://127.0.0.1:"+debug;
  const child=spawn(exe,[],{windowsHide:true,stdio:"ignore",env:{...process.env,
    VILLAGE_P0_DATA_DIR:data,WEBVIEW2_USER_DATA_FOLDER:profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:[
      "--remote-debugging-port="+debug,"--remote-debugging-address=127.0.0.1",
      "--disable-background-networking","--no-proxy-server",
      '--host-resolver-rules="MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE tauri.localhost, EXCLUDE ipc.localhost"',
    ].join(" "),
  }});
  let error;
  child.once("error",e=>{error=e});
  let browser;
  try {
    let ready;
    for (let attempt=0;attempt<80;attempt++) {
      if (error || child.exitCode!==null) throw error ?? Error("fixture exited "+child.exitCode);
      ready=await fetch(endpoint+"/json/version").then(response=>response.ok).catch(()=>false);
      if (ready) break;
      await wait(125);
    }
    assert(ready,"WebView2 inspection endpoint did not become ready");
    browser=await chromium.connectOverCDP(endpoint);
    const context=browser.contexts().at(0);
    const page=context.pages().at(0) ?? await context.waitForEvent("page");
    context.on("request",request=>{
      if (/^https?:/i.test(request.url())&&!localRequest.test(request.url())) outside.push(request.url());
    });
    await context.route(/^https?:\/\/(?!tauri\.localhost(?:\/|$)|ipc\.localhost(?:\/|$))/,route=>route.abort());
    const readyText=page.getByText("数据库已打开",{exact:true});
    try {
      // CDP can expose the WebView's blank page before its first local navigation.
      await readyText.waitFor({timeout:20000});
      await page.reload();
      await readyText.waitFor({timeout:20000});
    } catch (failure) {
      await page.screenshot({path:join(out,label+"-startup-failure.png")}).catch(()=>{});
      console.error("P7 startup:",page.url(),(await page.locator("body").innerText().catch(()=>"")).slice(0,600));
      throw failure;
    }
    assert.match(await page.locator("dd").first().innerText(),/^SQLCipher 4\./);
    assert.equal(await page.locator("dd").nth(1).innerText(),"3");
    await action(page);
    await page.screenshot({path:join(out,label+".png"),scale:"css"});
    assert.deepEqual(outside,[],"candidate attempted a non-local HTTP request");
    execFileSync("powershell.exe",["-NoProfile","-Command",
      "(Get-Process -Id "+child.pid+").CloseMainWindow() | Out-Null"],{windowsHide:true,stdio:"ignore"});
    for(let i=0;i<50&&child.exitCode===null;i++) await wait(100);
    assert.equal(child.exitCode,0,"candidate did not close gracefully");
  } finally {
    if(child.exitCode===null) child.kill();
    await browser?.close().catch(()=>{});
  }
}
const navigate=(page,name)=>goModule(page, name);
async function verifyOldBusiness(page) {
  await navigate(page,"首页概览");
  await page.getByLabel("全局搜索").fill("LBC-0001");
  await page.getByRole("button",{name:"搜索",exact:true}).click();
  await page.getByRole("region",{name:"搜索结果"}).getByRole("link",{name:/合成甲/}).click();
  await page.getByRole("region",{name:"合成甲",exact:true}).getByText("LBC-0001",{exact:true}).waitFor();
  await navigate(page,"档案资料中心");
  await page.getByLabel("资料分类").selectOption("business");
  await page.getByLabel("文件名或归属").fill("p4-acceptance.txt");
  await page.getByRole("button",{name:"查询",exact:true}).click();
  await page.getByRole("row").filter({hasText:"p4-acceptance.txt"}).getByRole("link").click();
  const project=page.getByRole("region",{name:"工程档案详情",exact:true});
  await project.getByText("p4-acceptance.txt · 1 KiB",{exact:true}).waitFor();
  await project.getByRole("button",{name:"返回项目列表",exact:true}).click();
  await navigate(page,"证明及文书");
  await page.getByRole("button",{name:"文书历史",exact:true}).click();
  await page.getByRole("row").filter({hasText:"P5-DOC001"}).getByRole("button",{name:"PDF",exact:true}).click();
  const pdf=page.getByRole("region",{name:"PDF 文件预览"});
  for(const n of [1,2]) {
    if(n===2) await pdf.getByRole("button",{name:"下一页",exact:true}).click();
    const canvas=pdf.getByLabel("PDF 第 "+n+" 页",{exact:true});
    await canvas.waitFor();
    await canvas.scrollIntoViewIfNeeded();
    await page.waitForFunction(label=>{
      const node=document.querySelector('canvas[aria-label="'+label+'"]');
      if(!node||!node.width||!node.height)return false;
      const pixels=node.getContext("2d").getImageData(0,0,node.width,node.height).data;
      let dark=0;
      for(let i=0;i<pixels.length;i+=4) if(pixels[i+3]===255&&pixels[i]<96&&pixels[i+1]<96&&pixels[i+2]<96&&++dark>100)return true;
      return false;
    },"PDF 第 "+n+" 页",{timeout:15000});
  }
  await page.getByRole("dialog").getByRole("button",{name:"关闭",exact:true}).click();
}
const marker="P7 synthetic portable lifecycle";
await copyFile(fromPath,exe);
await run("old-snapshot-open",async page=>{
  await verifyOldBusiness(page);
  await navigate(page,"系统设置");
  await page.getByLabel("村委会名称").fill(marker);
  await page.getByRole("button",{name:"保存设置",exact:true}).click();
  await page.getByText("系统设置已保存。",{exact:true}).waitFor();
  const audit = await page.evaluate(()=>window.__TAURI_INTERNALS__.invoke("system_history",{
    page:0,filter:{module:"system",action:"configure",outcome:"success",start:"",end:""},
  }));
  assert(audit.length>0);
  assert(!JSON.stringify(audit).includes(marker));
  assert.deepEqual(Object.keys(audit[0]).sort(),["action","code","date","id","module","outcome"]);
});
await cipherHeader();
const dbBefore=await hash(dataDb);
await rename(exe,join(retired,basename(exe)));
await assert.rejects(lstat(exe),{code:"ENOENT"});
assert.equal(await hash(dataDb),dbBefore);
await copyFile(fromPath,exe);
await run("portable-reopen",async page=>{
  await page.getByText(marker,{exact:true}).waitFor();
  await verifyOldBusiness(page);
});
for (const [file,expected] of sourceHashes) assert.equal(await hash(file),expected);
await cipherHeader();
assert(!(await readFile(dataDb)).includes(Buffer.from(marker)));
assert.deepEqual(await readdir(join(data,"temp")),[], "persistent application temp must be empty");
const result={source:"P5 synthetic fixture",copiedEncryptedFiles:sourceHashes.size,fixtureSha256:sha.toLowerCase(),
  oldDataOpens:true,removedOnlyProgram:true,reopenedAfterProgramReplacement:true,sourceUnchanged:true,
  externalHttpRequests:outside.length,tempFiles:0,configureAuditOmitsPayload:true,installerTested:false};
await writeFile(join(out,"lifecycle-results.json"),JSON.stringify(result,null,2));
console.log(JSON.stringify(result));
