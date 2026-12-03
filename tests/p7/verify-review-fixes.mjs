import assert from "node:assert/strict";
import { copyFile, readFile, readdir, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";

const invoke = (page, command, args = {}) => page.evaluate(
  ({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args },
);
const button = (page, name) => page.getByRole("button", { name, exact: true });
const navigate = (page, name) => page.getByRole("navigation", { name: "业务导航" })
  .getByRole("link", { name, exact: true }).click();

export async function verifyReviewFixes(run, session) {
  const data = join(session, "review-fixes");
  const backups = join(data, "backups");
  const backupCopy = join(session, "review-recovery.vmbackup");
  const marker = join(data, "config", "active-set");
  const key = join(data, "database", "master.dpapi");
  const heldKey = join(data, "database", "master.dpapi.held");
  const database = join(data, "database", "village.db");
  const backupPath = id => join(backups, id + ".vmbackup");

  await run("audit regressions", async page => {
    await navigate(page, "村民档案");
    await page.getByRole("link", { name: "导入村民名册", exact: true }).click();
    const roster = "档案编号,登记姓名,公民身份号码\nRV-A01,审查合成同名,99010119800101321X\nRV-A02,审查合成同名,99010119800101322X\n";
    await page.getByLabel("源表格").setInputFiles({
      name: "review-homonyms.csv", mimeType: "text/csv", buffer: Buffer.from(roster),
    });
    await button(page, "确认导入").click();
    await page.getByText("已导入：新增 2 条，更新 0 条。", { exact: true }).waitFor();

    const table = "engineering_projects";
    const project = await invoke(page, "specialty_save", {
      table, row: null, values: {
        project_no: "RV-P-LEGACY", name: "旧工程缺金额", location: "合成地点",
        construction_content: "合成范围", status: "active",
      },
    });
    await navigate(page, "村级工程项目");
    await page.getByRole("row").filter({ hasText: "旧工程缺金额" })
      .getByRole("button", { name: "查看", exact: true }).click();
    await button(page, "编辑记录").click();
    const edit = page.getByRole("dialog", { name: "编辑工程档案", exact: true });
    assert.equal(await edit.getByLabel(/项目金额/).evaluate(field => field.required), false);
    await edit.getByLabel("项目名称").fill("旧工程已更正");
    await button(edit, "保存记录").click();
    await page.getByRole("row").getByText("旧工程已更正", { exact: true }).waitFor();
    const updated = await invoke(page, "specialty_detail", { table, record: project });
    assert.equal(updated.values.name,"旧工程已更正");
    assert.equal(updated.values.budget_cents,undefined);

    await invoke(page, "system_backup_schedule", { automatic: false, time: "02:00", retention: 3 });

    const dialog = page.getByRole("dialog", { name: "工程档案详情", exact: true });
    const details = page.getByRole("row").filter({ hasText: "旧工程已更正" });
    await button(details, "查看").click();
    await dialog.getByLabel(/选择归档资料/).setInputFiles({
      name: "review-void-project.txt", mimeType: "text/plain", buffer: Buffer.from("synthetic project file"),
    });
    const voidControl = dialog.getByRole("button", { name: "作废资料 review-void-project.txt", exact: true });
    await voidControl.waitFor();
    const file = (await invoke(page, "archive_file_list", { kind: table, owner: project }))[0];
    assert(file.created_at);
    const another = await invoke(page, "specialty_save", {
      table, row: null, values: { name: "另一个合成工程", budget_cents: "100.01" },
    });
    await assert.rejects(invoke(page, "archive_project_file_void", { owner: another, id: file.id }), /不属于此项目/);
    await voidControl.click();
    await button(dialog.getByRole("group", { name: "确认作废资料" }), "取消").click();
    assert.equal((await invoke(page, "archive_file_list", { kind: table, owner: project })).length, 1);
    await voidControl.click();
    await button(dialog, "确认作废").click();
    await dialog.getByText("已作废所选资料。", { exact: true }).waitFor();
    assert.deepEqual(await invoke(page, "archive_file_list", { kind: table, owner: project }), []);
    assert.deepEqual(await invoke(page, "office_archive_list", {
      kind: "business", query: "review-void-project.txt", offset: 0,
    }), []);
    assert((await readdir(join(data, "attachments"))).includes(file.id + ".vma"));
    await button(dialog, "关闭").click();
    console.log("Review fixes: project-file void requires matching owner and confirmation, hides both listings, retains encrypted file");

    const first = await invoke(page, "system_backup_now", { password: null });
    const damaged = await invoke(page, "system_backup_now", { password: null });
    async function corrupt(id) {
      const file = backupPath(id);
      const bytes = await readFile(file);
      bytes[bytes.length - 1] ^= 1;
      await writeFile(file, bytes);
    }
    await corrupt(damaged.id);
    await invoke(page, "system_backup_schedule", { automatic: false, time: "02:00", retention: 2 });
    const latest = await invoke(page, "system_backup_now", { password: null });
    const rows = await invoke(page, "system_backups", { page: 0 });
    for (const id of [first.id, latest.id]) {
      assert.equal(rows.find(row => row.id === id).status, "verified");
      assert((await readdir(backups)).includes(id + ".vmbackup"));
    }
    assert.equal(rows.find(row => row.id === damaged.id).result, "invalid_backup");

    await copyFile(backupPath(latest.id), backupCopy);
    await corrupt(latest.id);
    const rejected = join(session, "review-rejected.vmbackup");
    await assert.rejects(invoke(page, "system_backup_export", { key: latest.id, fixture: rejected }), /无法通过验证/);
    const refreshed = await invoke(page, "system_backups", { page: 0 });
    assert.equal(refreshed.find(row => row.id === latest.id).result, "invalid_backup");
    assert(!(await readdir(session)).includes("review-rejected.vmbackup"));
    console.log("Review fixes: distinct same-name residents imported, legacy null amount preserved, damaged backups excluded and rejected on export");
  }, { data });

  await rename(key, heldKey);
  const oldDatabase = await readFile(database);
  const oldKey = await readFile(heldKey);
  await run("unreadable database recovery", async page => {
    await page.getByRole("link", { name: "打开数据备份与恢复", exact: true }).click();
    await page.getByRole("heading", { name: "本机备份目录", exact: true }).waitFor();
    assert.equal((await invoke(page, "system_backup_availability")).mode, "emergency");
    await button(page, "恢复备份文件").click();
    const recovery = page.getByRole("dialog", { name: "恢复数据", exact: true });
    assert(await button(recovery, "选择文件并恢复").isDisabled());
    await button(recovery, "关闭").click();
    await assert.rejects(invoke(page, "system_backup_file", {
      fixture: backupCopy, apply: true, confirmed: false,
    }), /请先确认/);
    const verified = await invoke(page, "system_backup_file", {
      fixture: backupCopy, apply: false, confirmed: false,
    });
    assert.equal(verified.schema, 3);
    const restored = await invoke(page, "system_backup_file", {
      fixture: backupCopy, apply: true, confirmed: true,
    });
    assert.equal(restored.emergency, true);
    assert.match(await readFile(marker, "utf8"), /^[0-9a-f-]{36}$/);
  }, { data, ready: "数据库尚未打开" });
  assert.deepEqual(await readFile(database), oldDatabase);
  assert.deepEqual(await readFile(heldKey), oldKey);
  await run("reopened emergency snapshot", async page => {
    assert.equal((await invoke(page, "system_backup_availability")).mode, "normal");
    await navigate(page, "村民档案");
    await page.getByText("RV-A01", { exact: true }).waitFor();
    await page.getByText("RV-A02", { exact: true }).waitFor();
  }, { data });
  console.log("Review fixes: confirmed emergency restore reopened both residents, original database and held key unchanged");
}
