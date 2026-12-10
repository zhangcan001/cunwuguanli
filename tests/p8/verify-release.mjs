
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, readFile, readdir, stat, writeFile } from "node:fs/promises";
import { dirname, join, relative, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

assert.equal(process.env.USERNAME?.toLowerCase(), "wdagutilityaccount", "Run only in Windows Sandbox");
assert.equal(process.argv.length, 5);
const [candidate, legacy, evidence] = process.argv.slice(2).map(value => resolve(value));
const app = join(candidate, "VillageManagement.exe");
const release = JSON.parse((await readFile(join(candidate, "build-receipt.json"), "utf8")).replace(/^\uFEFF/, ""));
const setup = join(candidate, `VillageManagement-${release.version}-x64-Setup.exe`);
const beforeFixture = join(dirname(legacy), "test-stop-BEFORE.exe");
const afterFixture = join(dirname(legacy), "test-stop-AFTER.exe");
const program = join(process.env.LOCALAPPDATA, "Programs", "VillageManagement");
const installed = join(program, "village-management.exe");
const uninstaller = join(program, "uninstall.exe");
const data = join(process.env.LOCALAPPDATA, "VillageManagement");
const registry = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\local.village.management";
const results = {};

async function exists(file) {
  try {
    await stat(file);
    return true;
  } catch (error) {
    if (error.code === "ENOENT") return false;
    throw error;
  }
}
async function hash(file) {
  return createHash("sha256").update(await readFile(file)).digest("hex");
}
async function dataHashes() {
  const values = {};
  for (const area of ["database", "attachments", "backups"]) {
    for (const entry of await readdir(join(data, area), { withFileTypes: true })) {
      if (entry.isFile()) {
        const file = join(data, area, entry.name);
        values[relative(data, file)] = await hash(file);
      }
    }
  }
  return values;
}
function installedVersion() {
  try {
    return execFileSync("reg.exe", ["query", registry, "/v", "DisplayVersion", "/reg:64"], {
      encoding: "utf8", stdio: ["ignore", "pipe", "ignore"],
    }).match(/\bREG_SZ\s+([0-9.]+)/)?.[1];
  } catch {
    return undefined;
  }
}
function powershell(command, env = process.env) {
  return execFileSync("powershell.exe", ["-NoProfile", "-Command", command], {
    encoding: "utf8", env, windowsHide: true, timeout: 10000,
  }).trim();
}

async function run(exe, name, test) {
  const env = {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER: join(process.env.TEMP, "VillageWebView-" + name),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--disable-background-networking --force-renderer-accessibility",
    VILLAGE_SCREENSHOT: join(evidence, name + ".png"),
  };
  delete env.VILLAGE_P0_DATA_DIR;
  const child = spawn(exe, [], { env, windowsHide: true, stdio: "ignore" });
  let childError;
  child.once("error", error => { childError = error; });
  try {
    let title;
    const oldTitle = "村务综合管理系统";
    const expectedTitle = name === "legacy-1.0.0" ? oldTitle : release.productName ?? oldTitle;
    for (let attempt = 0; attempt < 30; attempt++) {
      if (childError || child.exitCode !== null) throw childError ?? new Error(name + " exited: " + child.exitCode);
      title = powershell("[Console]::OutputEncoding=[Text.Encoding]::UTF8; (Get-Process -Id " + child.pid + " -ErrorAction SilentlyContinue).MainWindowTitle", env);
      if (title === expectedTitle) break;
      await wait(350);
    }
    assert.equal(title, expectedTitle, name + " main window");
    await wait(1800);
    const visibleState = powershell([
      "Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Drawing,System.Windows.Forms",
      "$ErrorActionPreference='Stop'",
      "$win = Get-Process -Id " + child.pid,
      "$element = [Windows.Automation.AutomationElement]::FromHandle($win.MainWindowHandle)",
      "$items = $element.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)",
      "$ready = ($items | Where-Object { $_.Current.Name -eq (" +
        [0x6570, 0x636e, 0x5e93, 0x5df2, 0x6253, 0x5f00].map(n => "[string][char]" + n).join("+") +
      ") } | Measure-Object).Count -gt 0",
      "$rect = $element.Current.BoundingRectangle",
      "$desktop = [Windows.Forms.Screen]::FromHandle($win.MainWindowHandle).Bounds",
      "$box = [Drawing.Rectangle]::Intersect($desktop,[Drawing.Rectangle]::new([int]$rect.X,[int]$rect.Y,[int]$rect.Width,[int]$rect.Height))",
      "$bmp = [Drawing.Bitmap]::new($box.Width,$box.Height)",
      "$g = [Drawing.Graphics]::FromImage($bmp)",
      "try { $g.CopyFromScreen($box.Location,[Drawing.Point]::Empty,$box.Size); $bmp.Save($env:VILLAGE_SCREENSHOT,[Drawing.Imaging.ImageFormat]::Png) } finally { $g.Dispose(); $bmp.Dispose() }",
      "$ready",
    ].join("\n"), env);
    results[name] = { windowOpened: true, databaseReadyAccessible: visibleState === "True" };
    await test();
    powershell("(Get-Process -Id " + child.pid + ").CloseMainWindow() | Out-Null", env);
    for (let attempt = 0; attempt < 60 && child.exitCode === null; attempt++) await wait(100);
    assert.equal(child.exitCode, 0, name + " normal app shutdown");
  } finally {
    if (child.exitCode === null) child.kill();
  }
}

async function silent(exe) {
  const child = spawn(exe, ["/S"], { windowsHide: true, stdio: "ignore" });
  return new Promise((ok, fail) => {
    const timer = setTimeout(() => { child.kill(); fail(new Error("Timed out: " + exe)); }, 45000);
    child.once("error", error => { clearTimeout(timer); fail(error); });
    child.once("exit", code => { clearTimeout(timer); ok(code); });
  });
}
async function waitUninstalled() {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (!await exists(installed) && !await exists(uninstaller) && !installedVersion()) return;
    await wait(150);
  }
  throw new Error("Uninstaller did not finish");
}
async function checkEncryptedDatabase() {
  const sql = await readFile(join(data, "database", "village.db"));
  assert(sql.length > 512);
  assert(!sql.subarray(0, 16).equals(Buffer.from("SQLite format 3\0")));
  assert((await readFile(join(data, "database", "master.dpapi"))).length > 32);
}

try {
  assert(!installedVersion());
  assert(!await exists(program));
  assert(!await exists(data));
  const p9 = await exists(beforeFixture);
  if (!p9) await run(app, "standalone-fresh", checkEncryptedDatabase);
  const beforeLegacy = p9 ? undefined : await dataHashes();
  assert.equal(await silent(legacy), 0);
  assert.equal(installedVersion(), p9 ? "1.0.0" : "0.1.0");
  results.legacyPayloadSha256 = await hash(installed);
  assert.notEqual(results.legacyPayloadSha256, await hash(app));
  if (p9) {
    await run(installed, "legacy-1.0.0", checkEncryptedDatabase);
    assert.equal(results["legacy-1.0.0"].databaseReadyAccessible, true);
  } else {
    assert.deepEqual(await dataHashes(), beforeLegacy);
  }
  await mkdir(join(data, "attachments"), { recursive: true });
  await writeFile(join(data, "attachments", "sandbox-marker"), "Isolated lifecycle fixture marker");

  const beforeUpgrade = await dataHashes();
  if (p9) {
    assert.equal(await silent(beforeFixture), 73);
    assert.equal(await hash(installed), results.legacyPayloadSha256);
    assert.equal(installedVersion(), release.version);
    assert.equal(await silent(legacy), 1);
    assert.deepEqual(await dataHashes(), beforeUpgrade);
    assert.equal(await silent(afterFixture), 74);
    assert.equal(await hash(installed), await hash(app));
    assert.equal(installedVersion(), release.version);
    assert.equal(await silent(legacy), 1);
    assert.deepEqual(await dataHashes(), beforeUpgrade);
    results.interruptedBeforePromotionKeptOldExecutable = true;
    results.interruptedAfterPromotionKeptDowngradeBarrier = true;
  }
  assert.equal(await silent(setup), 0);
  assert.equal(installedVersion(), release.version);
  assert.equal(await hash(installed), await hash(app));
  assert.deepEqual(await dataHashes(), beforeUpgrade);
  assert.equal(await silent(legacy), 1);
  assert.equal(installedVersion(), release.version);
  assert.equal(await hash(installed), await hash(app));
  await run(installed, "installed-upgrade", async () => {
    await checkEncryptedDatabase();
    if (p9) {
      assert.notEqual(await hash(join(data, "database", "village.db")), beforeUpgrade["database\\village.db"]);
      assert.equal(await hash(join(data, "database", "master.dpapi")), beforeUpgrade["database\\master.dpapi"]);
      assert.equal(await hash(join(data, "attachments", "sandbox-marker")), beforeUpgrade["attachments\\sandbox-marker"]);
      const copies = await readdir(join(data, "backups", "pre-upgrade"));
      assert.equal(copies.filter(file => /^schema-2-.*\.vmbackup$/.test(file)).length, 1);
      results.preUpgradeBackupPublished = true;
    }
    assert.equal(await silent(setup), 1);
    assert.equal(await hash(installed), await hash(app));
  });
  assert.equal(results["installed-upgrade"].databaseReadyAccessible, true);
  results.upgradePreservedData = true;
  results.downgradeRefused = true;
  results.runningApplicationKeptOpen = true;

  const beforeUninstall = await dataHashes();
  const unrelated = join(program, "fixture-unrelated.txt");
  await writeFile(unrelated, "Isolated lifecycle fixture marker");
  assert.equal(await silent(uninstaller), 0);
  await waitUninstalled();
  assert(await exists(unrelated));
  assert.deepEqual(await dataHashes(), beforeUninstall);
  results.uninstallPreservedDataAndUnownedFiles = true;
  assert.equal(await silent(setup), 0);
  assert.equal(installedVersion(), release.version);
  assert.deepEqual(await dataHashes(), beforeUninstall);
  await run(installed, "reinstalled", checkEncryptedDatabase);
  assert.equal(results.reinstalled.databaseReadyAccessible, true);
  results.reinstallReopenedFiles = true;
  results.release = release;
  results.runtimeSha256 = await hash(app);
  results.installerSha256 = await hash(setup);
  results.operatingSystem = execFileSync("cmd.exe", ["/d", "/c", "ver"], { encoding: "utf8" }).trim();
  await writeFile(join(evidence, "native-results.json"), JSON.stringify(results, null, 2));
} catch (error) {
  await writeFile(join(evidence, "native-failure.txt"), error.stack ?? String(error));
  throw error;
}
