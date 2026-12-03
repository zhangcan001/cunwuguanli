import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, readFile, readdir, stat, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { join, relative, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const [candidate, legacy, evidence] = process.argv.slice(2).map(resolvePath);
function resolvePath(value) { return resolve(value); }
assert.equal(process.env.USERNAME?.toLowerCase(),"wdagutilityaccount","Only run this test in Windows Sandbox");
assert(candidate && legacy && evidence);
const { chromium } = createRequire(import.meta.url)(process.env.VILLAGE_PLAYWRIGHT_PACKAGE);
const app = join(candidate,"VillageManagement.exe");
const setup = join(candidate,"VillageManagement-1.0.0-x64-Setup.exe");
const program = join(process.env.LOCALAPPDATA,"Programs","VillageManagement");
const installed = join(program,"village-management.exe");
const data = join(process.env.LOCALAPPDATA,"VillageManagement");
const registry = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\local.village.management";
const results = {};
const external = new Set();

async function exists(file) {
  return stat(file).then(()=>true).catch(error=>{ if(error.code==="ENOENT")return false;throw error; });
}
async function hash(file) { return createHash("sha256").update(await readFile(file)).digest("hex"); }
async function dataHashes() {
  const values = {};
  for (const area of ["database","attachments","backups"]) {
    for(const name of (await readdir(join(data,area))).sort()) {
      const file = join(data,area,name);
      if ((await stat(file)).isFile()) values[relative(data,file)] = await hash(file);
    }
  }
  return values;
}
function installedVersion() {
  try {
    return execFileSync("reg.exe",["query",registry,"/v","DisplayVersion","/reg:64"],{encoding:"utf8",stdio:["ignore","pipe","ignore"]})
      .match(/\bREG_SZ\s+([0-9.]+)/)?.[1];
  } catch { return undefined; }
}
async function getPort() {
  const server = createServer();
  await new Promise((ok,fail)=>server.once("error",fail).listen(0,"127.0.0.1",ok));
  const port = server.address().port;
  await new Promise((ok,fail)=>server.close(error=>error?fail(error):ok()));
  return port;
}
const invoke = (page, command, args={}) => page.evaluate(
  ({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args), {command,args},
);
const button = (page,name) => page.getByRole("button",{name,exact:true});
const go = (page,name) => page.getByRole("navigation",{name:"业务导航"}).getByRole("link",{name,exact:true}).click();
async function run(exe, name, test, old=false) {
  const port = await getPort();
  const endpoint = "http://127.0.0.1:"+port;
  const env = {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER:join(process.env.TEMP,"VillageWebView-"+name),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:[
      "--remote-debugging-port="+port,"--remote-debugging-address=127.0.0.1",
      "--disable-background-networking","--no-proxy-server",
      '--host-resolver-rules="MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE tauri.localhost, EXCLUDE ipc.localhost"',
    ].join(" "),
  };
  if(old)env.VILLAGE_P0_DATA_DIR=data;
  else delete env.VILLAGE_P0_DATA_DIR;
  const child = spawn(exe,[],{env,windowsHide:true,stdio:"ignore"});
  let childError;
  child.once("error",error=>{childError=error;});
  let browser;
  try {
    let ready;
    for(let i=0;i<200;i++){
      if(childError||child.exitCode!==null)throw childError??new Error(name+" exited with "+child.exitCode);
      ready=await fetch(endpoint+"/json/version").then(response=>response.ok).catch(()=>false);
      if(ready)break;
      await wait(125);
    }
    assert(ready,name+": no WebView2 debug endpoint");
    const version=(await (await fetch(endpoint+"/json/version")).json()).Browser;
    results.webview=version;
    browser=await chromium.connectOverCDP(endpoint);
    const context=browser.contexts()[0];
    const page=context.pages()[0]??await context.waitForEvent("page");
    context.on("request",request=>{
      if(/^https?:\/\//.test(request.url())&&!/^https?:\/\/(tauri\.localhost|ipc\.localhost)(\/|$)/.test(request.url()))external.add(request.url());
    });
    const sqlReady=page.getByText("数据库已打开",{exact:true});
    await sqlReady.waitFor({timeout:20000});
    await page.reload();
    await sqlReady.waitFor({timeout:20000});
    assert.match(await page.locator("dd").first().innerText(),/^SQLCipher 4\./);
    assert.equal(await page.locator("dd").nth(1).innerText(),"2");
    await test(page);
    await page.screenshot({path:join(evidence,name+".png"),scale:"css"});
    execFileSync("powershell.exe",["-NoProfile","-Command",
      "(Get-Process -Id "+child.pid+").CloseMainWindow() | Out-Null"],{windowsHide:true,stdio:"ignore"});
    for(let i=0;i<50&&child.exitCode===null;i++)await wait(100);
    assert.equal(child.exitCode,0,name+": normal app shutdown");
  } finally {
    if(child.exitCode===null)child.kill();
    await browser?.close().catch(()=>{});
  }
}

async function silent(exe) {
  const child=spawn(exe,["/S"],{windowsHide:true,stdio:"ignore"});
  return new Promise((ok,fail)=>{
    const timer=setTimeout(()=>{child.kill();fail(new Error("Timed out: "+exe));},45000);
    child.once("error",error=>{clearTimeout(timer);fail(error);});
    child.once("exit",code=>{clearTimeout(timer);ok(code);});
  });
}
async function waitUninstalled() {
  for(let i=0;i<100;i++){
    if(!await exists(installed)&&!installedVersion())return;
    await wait(150);
  }
  throw new Error("Uninstaller did not finish");
}

async function checkRecord(page) {
  await go(page,"村民档案");
  await page.getByRole("link",{name:"P8 合成居民",exact:true}).click();
  await page.getByRole("heading",{name:"P8 合成居民 · P8-R01",exact:true}).waitFor();
  await page.getByText("p8-synthetic.txt · 1 KiB",{exact:true}).waitFor();
}

try {
  assert(!installedVersion());
  assert(!await exists(program));
  assert(!await exists(data));
  await run(app,"standalone-fresh",async page=>{
    await invoke(page,"system_backup_schedule",{automatic:false,time:"02:00",retention:30});
    await go(page,"村民档案");
    await button(page,"新增村民").click();
    await page.getByLabel("档案编号").fill("P8-R01");
    await page.getByLabel("姓名",{exact:true}).fill("P8 合成居民");
    await button(page,"保存档案").click();
    await page.getByRole("heading",{name:"P8 合成居民 · P8-R01",exact:true}).waitFor();
    await page.getByLabel(/选择附件/).setInputFiles({
      name:"p8-synthetic.txt", mimeType:"text/plain", buffer:Buffer.from("P8 synthetic archival evidence"),
    });
    await page.getByText("p8-synthetic.txt · 1 KiB",{exact:true}).waitFor();
    const backup=await invoke(page,"system_backup_now",{password:null});
    assert.equal(backup.verified.attachments,1);
  });
  const sql=await readFile(join(data,"database","village.db"));
  assert(sql.length>512);
  assert(!sql.subarray(0,16).equals(Buffer.from("SQLite format 3\0")));
  assert((await readFile(join(data,"database","master.dpapi"))).length>32);
  results.standaloneColdStart=true;
  const beforeLegacy=await dataHashes();
  assert.equal(await silent(legacy),0);
  assert.equal(installedVersion(),"0.1.0");
  assert.deepEqual(await dataHashes(),beforeLegacy);
  await run(installed,"legacy-package",checkRecord,true);

  const beforeUpgrade=await dataHashes();
  assert.equal(await silent(setup),0);
  assert.equal(installedVersion(),"1.0.0");
  assert.equal(await hash(installed),await hash(app));
  assert.deepEqual(await dataHashes(),beforeUpgrade);
  assert.equal(await silent(legacy),1);
  assert.equal(installedVersion(),"1.0.0");
  assert.equal(await hash(installed),await hash(app));
  await run(installed,"installed-upgrade",async page=>{
    await checkRecord(page);
    assert.equal(await silent(setup),1);
    await page.getByRole("heading",{name:"P8 合成居民 · P8-R01",exact:true}).waitFor();
    assert.equal(await hash(installed),await hash(app));
  });
  results.upgradePreservedData=true;
  results.downgradeRefused=true;
  results.runningApplicationKeptOpen=true;

  const beforeUninstall=await dataHashes();
  const unrelated=join(program,"fixture-unrelated.txt");
  await writeFile(unrelated,"P8 synthetic unowned program-directory file");
  assert.equal(await silent(join(program,"uninstall.exe")),0);
  await waitUninstalled();
  assert(await exists(unrelated));
  assert.deepEqual(await dataHashes(),beforeUninstall);
  results.uninstallPreservedDataAndUnownedFiles=true;
  assert.equal(await silent(setup),0);
  assert.equal(installedVersion(),"1.0.0");
  assert.deepEqual(await dataHashes(),beforeUninstall);
  await run(installed,"reinstalled",checkRecord);
  results.reinstallReopenedFiles=true;
  assert.deepEqual([...external],[]);
  results.externalWebViewRequests=0;
  results.runtimeSha256=await hash(app);
  results.installerSha256=await hash(setup);
  results.operatingSystem=execFileSync("cmd.exe",["/d","/c","ver"],{encoding:"utf8"}).trim();
  await mkdir(evidence,{recursive:true});
  await writeFile(join(evidence,"native-results.json"),JSON.stringify(results,null,2));
  console.log(JSON.stringify(results,null,2));
} catch(error) {
  await writeFile(join(evidence,"native-failure.txt"),error.stack??String(error));
  throw error;
}
