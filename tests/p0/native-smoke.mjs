import { goModule } from "./module-nav.mjs";
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, readdir, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { createRequire } from "node:module";
import { resolve, join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { performance } from "node:perf_hooks";
import { verifyPopulation } from "../p1/verify-population.mjs";
import { verifySpreadsheets, verifySpreadsheetReopen } from "../p2/verify-spreadsheets.mjs";
import { verifySpecialty, verifySpecialtyReopen } from "../p3/verify-specialty.mjs";
import { verifyCollective, verifyCollectiveReopen } from "../p4/verify-collective.mjs";
import { verifyOffice, verifyOfficeReopen } from "../p5/verify-office.mjs";
import { verifySystem, verifySystemReopen } from "../p6/verify-system.mjs";
import { verifyReviewFixes } from "../p7/verify-review-fixes.mjs";
import { verifyWorkflowAudit } from "../p7/verify-workflow-audit.mjs";
import { verifyP11 } from "../p11/verify-workflows.mjs";
import { verifyResidentCard } from "../p11/verify-resident-card.mjs";
import { verifyAllImports } from "../p10/verify-all-imports.mjs";
import { verifyP9BackupWarning } from "../p9/verify-backup-warning.mjs";
import { verifyWorkflow104 } from "./verify-workflow-104.mjs";
import { verifyWorkflow109 } from "./verify-workflow-109.mjs";

const require = createRequire(import.meta.url);
const { productName } = JSON.parse(await readFile(new URL("../../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const { chromium } = require(process.env.VILLAGE_PLAYWRIGHT_PACKAGE ?? "playwright");
const executable = resolve(process.argv[2]);
const artifacts = resolve(process.argv[3] ?? ".p0");
await mkdir(artifacts, { recursive: true });
const session = await mkdtemp(join(artifacts, "native-"));
const storage = join(session, "data");

async function getPort() {
  const socket = createServer();
  await new Promise((ok, fail) => socket.once("error", fail).listen(0, "127.0.0.1", ok));
  const { port } = socket.address();
  await new Promise((ok) => socket.close(ok));
  return port;
}

async function run(title, test, { data = storage, ready: expectedStatus = "数据库已打开" } = {}) {
  const port = await getPort();
  const start = performance.now();
  const endpoint = `http://127.0.0.1:${port}`;
  const child = spawn(executable, [], {
    windowsHide: true,
    stdio: "ignore",
    env: {
      ...process.env,
      VILLAGE_P0_DATA_DIR: data,
      WEBVIEW2_USER_DATA_FOLDER: join(session, data === storage ? "webview" : "webview-review"),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: [
        `--remote-debugging-port=${port}`, "--remote-debugging-address=127.0.0.1",
        "--disable-background-networking", "--no-proxy-server",
        '--host-resolver-rules="MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE tauri.localhost, EXCLUDE ipc.localhost"',
      ].join(" "),
    },
  });
  let error;
  child.once("error", (failure) => { error = failure; });
  try {
    let ready;
    for (let attempt = 0; attempt < 80; attempt++) {
      if (error || child.exitCode !== null) throw error ?? Error(`native process exited ${child.exitCode}`);
      ready = await fetch(endpoint + "/json/version").then((response) => response.ok).catch(() => false);
      if (ready) break;
      await wait(125);
    }
    assert(ready, "WebView2 inspection endpoint did not become ready");
    const version = (await (await fetch(endpoint + "/json/version")).json()).Browser;
    const expected = process.env.VILLAGE_P0_EXPECT_WEBVIEW_VERSION;
    if (expected) assert(version.includes(expected), version);
    const browser = await chromium.connectOverCDP(endpoint);
    const context = browser.contexts().at(0);
    const page = context.pages().at(0) ?? await context.waitForEvent("page");
    let testFailed = false;
    try {
      await page.getByText(expectedStatus, { exact: true }).waitFor({ timeout: 15_000 });
      const nativeReadyMs = Math.round(performance.now() - start);
      const cipher = await page.locator("dd").first().innerText();
      if (expectedStatus === "数据库已打开") {
        assert.match(cipher, /^SQLCipher 4\./);
        assert.equal(await page.locator("dd").nth(1).innerText(), "5");
      }
      await test(context, page, child);
      return { title, nativeReadyMs, cipher, webview: version };
    } catch (error) {
      testFailed = true;
      throw error;
    } finally {
      // Detach after the owned process has received WM_CLOSE.
      try {
        if (testFailed && child.exitCode === null) child.kill();
        else if (child.exitCode === null) {
          execFileSync("powershell.exe", ["-NoProfile", "-Command",
            `(Get-Process -Id ${child.pid}).CloseMainWindow() | Out-Null`],
          { windowsHide: true, stdio: "ignore" });
        }
      } catch {
        child.kill();
      }
      for (let attempt = 0; attempt < 30 && child.exitCode === null; attempt++) await wait(100);
      if (!testFailed) assert.equal(child.exitCode, 0, "native window did not close normally");
      await browser.close().catch(() => {});
    }
  } finally {
    if (child.exitCode === null) child.kill();
  }
}

let populationRoute;
const testSystem = process.env.VILLAGE_VERIFY_SYSTEM === "1";
const testSpreadsheet = process.env.VILLAGE_VERIFY_SPREADSHEET === "1" || testSystem;
const deskBatch = process.env.VILLAGE_VERIFY_DESK_BATCH === "1";
const testSpecialty = deskBatch || process.env.VILLAGE_VERIFY_SPECIALTY === "1" || testSystem;
const testOffice = process.env.VILLAGE_VERIFY_OFFICE === "1" || testSystem;
const testCollective = process.env.VILLAGE_VERIFY_COLLECTIVE === "1" || testOffice;
const first = await run("cold start", async (context, page) => {
  const requests = [];
  page.on("request", (request) => requests.push(request.url()));
  await context.route(/^https?:\/\/(?!tauri\.localhost|ipc\.localhost)/, (route) => route.abort());
  await page.reload();
  await page.getByText("数据库已打开", { exact: true }).waitFor();
  assert.equal(await page.title(), productName);
  assert((await page.locator("header.top").innerText()).includes(productName));
  assert.equal(await page.locator(".sidebar a").count(), 23);
  assert(!await page.locator(".sidebar").innerText().then((text) => text.includes("村民小组")));
  const sessionCdp = await context.newCDPSession(page);
  for (const [width, height] of [[1280, 720], [1440, 900]]) {
    await sessionCdp.send("Emulation.setDeviceMetricsOverride", {
      width, height, deviceScaleFactor: 1, mobile: false,
    });
    assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
    const labelLines = await page.locator("dt").evaluateAll((labels) => labels.map((label) => {
      const content = document.createRange();
      content.selectNodeContents(label);
      return content.getClientRects().length;
    }));
    assert.deepEqual(labelLines, [1, 1], "status labels must each fit on one line");
    await page.screenshot({ scale: "css", path: join(artifacts, `native-${width}x${height}.png`) });
  }
  await goModule(page, "村民档案");
  await page.getByRole("heading", { name: "村民档案", exact: true }).waitFor();
  await page.getByRole("heading", { name: "档案列表", exact: true }).waitFor();
  const businessNav = page.getByRole("navigation", { name: "业务导航" });
  assert.equal(await businessNav.getByRole("button", { name: "人口档案" }).getAttribute("aria-expanded"), "true");
  assert.equal(await businessNav.getByRole("link", { name: "村级工程项目", exact: true }).count(), 0);
  assert.equal(await page.getByLabel("最小年龄").isVisible(), false);
  await page.getByRole("button", { name: "更多筛选", exact: true }).click();
  assert.equal(await page.getByLabel("最小年龄").isVisible(), true);
  await page.getByRole("button", { name: "更多筛选", exact: true }).click();
  await page.screenshot({ scale: "css", path: join(artifacts, "native-business.png") });
  for (const name of (await page.locator(".sidebar a").allTextContents()).slice(1)) {
    await goModule(page, name);
    await page.getByRole("heading", { name, exact: true }).waitFor();
  }
  if (process.env.VILLAGE_VERIFY_POPULATION === "1" || testSpecialty || testCollective) populationRoute = await verifyPopulation(page, artifacts);
  if (testSpreadsheet) await verifySpreadsheets(page, artifacts, sessionCdp);
  if (testSpecialty) await verifySpecialty(page, artifacts, sessionCdp, { deskOnly: deskBatch && !testSystem, skipElection: process.env.VILLAGE_VERIFY_NO_ELECTION === "1" });
  if (testCollective) await verifyCollective(page, artifacts, sessionCdp);
  if (testOffice) await verifyOffice(page, artifacts, sessionCdp);
  if (testSystem) await verifySystem(page, artifacts, session, sessionCdp);
  else {
    await goModule(page, "首页概览");
    await page.getByText("数据库已打开", { exact: true }).waitFor();
  }
  const outside = requests.filter((target) => !/^https?:\/\/(tauri\.localhost|ipc\.localhost)(\/|$)/.test(target));
  assert.deepEqual(outside, []);
});
const second = await run("warm reopen", async (_, page) => {
  if (testSystem) await verifySystemReopen(page);
  if (testSpreadsheet) await verifySpreadsheetReopen(page);
  if (testSpecialty) await verifySpecialtyReopen(page);
  if (testCollective) await verifyCollectiveReopen(page);
  if (testOffice) await verifyOfficeReopen(page);
  if (populationRoute) {
    await page.goto(page.url().split("#")[0] + "#" + populationRoute);
    await page.getByRole("heading", { name: "合成新户", exact: true }).waitFor();
    assert.equal(await page.locator(".record-facts").getByText("P1-H02", { exact: true }).innerText(), "P1-H02");
    await page.getByRole("button", { name: "档案附件", exact: true }).click();
    await page.getByText("synthetic.txt · 1 KiB", { exact: true }).waitFor();
    console.log("P1: resident and household CRUD forms, precise ID lookup, edits, head change, split, merge, attachment export, and reopen passed");
  }
});
if (process.env.VILLAGE_VERIFY_REVIEW === "1") {
  await verifyWorkflowAudit(run, artifacts, session);
  await verifyReviewFixes((title, action, options) => run(title, (_, page) => action(page), options), session);
}
if (process.env.VILLAGE_VERIFY_P9 === "1") {
  await verifyP9BackupWarning(run, session);
}

if (process.env.VILLAGE_VERIFY_P11 === "1") {
  await verifyP11(run, session);
}
if (process.env.VILLAGE_VERIFY_RESIDENT_CARD === "1" || process.env.VILLAGE_VERIFY_P11 === "1") {
  await verifyResidentCard(run, session);
}
if (process.env.VILLAGE_VERIFY_WORKFLOW_104 === "1") await verifyWorkflow104(run, session);
if (process.env.VILLAGE_VERIFY_WORKFLOW_109 === "1") await verifyWorkflow109(run, session);
if (process.env.VILLAGE_VERIFY_ALL_IMPORTS === "1") {
  const allData=join(session,"all-import-data");
  await verifyAllImports((title, test) => run(title, test, {data: allData}), join(artifacts,"all-imports"));
}

for (const name of ["database", "attachments", "config", "backups", "logs", "temp"]) {
  assert((await readdir(storage)).includes(name));
}
if (testSpreadsheet || testSpecialty || testCollective) assert.deepEqual(await readdir(join(storage, "temp")), []);
const dbPath = join(storage, "database", "village.db");
const bytes = await readFile(dbPath);
assert(bytes.length > 512);
assert.notDeepEqual(bytes.subarray(0, 16), Buffer.from("SQLite format 3\0"));
assert((await readFile(join(storage, "database", "master.dpapi"))).length > 32);
const results = { first, second, dbPath: "data/database/village.db", localDbBytes: bytes.length };
await writeFile(join(artifacts, "native-results.json"), JSON.stringify(results, null, 2));
console.log(JSON.stringify(results));
console.log(`Native smoke: 23 routes, 1280×720 and 1440×900, zero non-local WebView requests; fixture ${session}`);
