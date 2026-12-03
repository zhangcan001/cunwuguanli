import assert from "node:assert/strict";
import { rename, unlink, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifyP9BackupWarning(run, session) {
  const data = join(session, "p9-backup");
  await run("P9 automatic backup failure warning", async (_, page) => {
    const invoke = (command, args) => page.evaluate(
      ([name, values]) => window.__TAURI_INTERNALS__.invoke(name, values), [command, args]);
    const directory = join(data, "backups");
    const saved = join(data, "backups-test-original");
    await rename(directory, saved);
    try {
      await writeFile(directory, "Isolated P9 backup destination failure fixture", { flag: "wx" });
      await invoke("system_backup_schedule", { automatic: true, time: "00:00", retention: 3 });
      await page.getByRole("navigation", { name: "业务导航" })
        .getByRole("link", { name: "数据备份与恢复", exact: true }).click();
      await page.getByRole("alert").filter({ hasText: "上次自动备份未完成" })
        .waitFor({ timeout: 55_000 });
      const entries = (await invoke("system_backups", { page: 0 })).filter(entry => entry.mode === "automatic");
      assert.equal(entries.length, 1, "failed job must not be rerun on each scheduler tick");
      assert.equal(entries[0].status, "failed");
      await page.getByRole("row").filter({ hasText: "自动" }).filter({ hasText: "失败" }).waitFor();
    } finally {
      await unlink(directory);
      await rename(saved, directory);
    }
    await page.getByRole("button", { name: "立即备份", exact: true }).click();
    await page.getByText("本机备份已生成并校验。", { exact: true }).waitFor();
    console.log("P9: automatic job failure reached the real backup page; manual backup recovered after the fixture fault was removed");
  }, { data });
}
