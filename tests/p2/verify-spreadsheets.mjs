import { goModule, goLink } from "../p0/module-nav.mjs";

import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifySpreadsheets(page, artifacts, cdp) {
  const button = name => page.getByRole("button", { name, exact: true });
  const showSource = async () => {
    if (await button("更换来源").isVisible()) await button("更换来源").click();
  };
  const choose = async path => {
    await showSource();
    await page.getByLabel("源表格").and(page.locator("input:enabled")).setInputFiles(path);
  };
  const batchRow = file => page.getByRole("row").filter({ hasText: file });
  const go = name => goLink(page, name);
  const write = async (name, contents) => {
    const path = join(artifacts, name);
    await writeFile(path, contents, "utf8");
    return path;
  };

  const legacy = new URL("../p0/fixtures/legacy.xls", import.meta.url);
  const legacyBytes = await readFile(legacy);
  const source = await write("p2-source.csv",
    "\ufeff档案编号,登记文本,地址备注,身份证号码,联系电话\n00027,合成表格甲,合成甲住址,990101198001013215,18800004567\n00028,合成表格乙,合成乙住址,,\n");
  const sourceBytes = await readFile(source);
  const invalid = await write("p2-invalid.csv",
    "档案编号,登记文本,地址备注,身份证号码,联系电话\n00027,另一人,,990101198001013207,\n00029,合成表格丙,,字母,\n");
  const households = await write("p2-households.csv", "家庭编号,家庭名称,家庭地址\nP2H-1,合成表格家庭,隔离家庭地址");

  await go("Excel 导入导出");
  await choose({ name: "legacy.xls", mimeType: "application/vnd.ms-excel", buffer: legacyBytes });
  await page.getByRole("heading", { name: "字段映射", exact: true }).waitFor();
  await showSource();
  assert.deepEqual(await page.getByLabel("工作表").locator("option").allTextContents(), ["人员", "家庭"]);
  await page.getByLabel("工作表").selectOption("家庭");
  await button("生成预览").waitFor();
  const uncertain = await write("p10-header-manual.csv", "历史名册\n\n甲栏,乙栏\n合成待核,00061");
  await choose(uncertain);
  await page.getByRole("alert").filter({ hasText: "无法可靠识别表头" }).waitFor();
  assert.equal(await button("生成预览").isVisible(), false);
  assert.equal(await button("确认导入").isVisible(), false);
  await page.getByLabel("表头起始行").fill("3");
  await page.getByLabel("表头结束行").fill("3");
  await button("应用表头").click();
  await button("更换来源").waitFor();
  await showSource();
  await page.getByText("当前表头：原表第 3 行。", { exact: true }).waitFor();
  await button("返回字段映射").click();
  assert.equal(await button("生成预览").isEnabled(), true);
  await page.getByLabel(/^姓名/).selectOption("0");
  await page.getByLabel(/^个人档案编号/).selectOption("1");
  await button("生成预览").click();
  await page.getByRole("table", { name: "预览结果", exact: true })
    .getByRole("row").filter({ hasText: "合成待核" }).waitFor();
  await choose(source);
  await page.locator(".desk-source-summary").getByText("p2-source.csv", { exact: true }).waitFor();
  assert.equal(await page.getByLabel(/^个人档案编号/).inputValue(), "0");
  assert.equal(await page.getByLabel(/^身份证号码/).inputValue(), "3");
  const name = page.getByLabel(/^姓名/);
  const address = page.getByLabel(/^现住址/);
  assert.equal(await name.inputValue(), "");
  await name.selectOption("1");
  await address.selectOption("2");
  await page.getByLabel("模板名称").fill("合成映射模板");
  await button("保存映射模板").click();
  await page.getByText("映射模板已保存。", { exact: true }).waitFor();
  await choose(source);
  await page.getByLabel("已有模板").selectOption({ label: "合成映射模板" });
  assert.equal(await name.inputValue(), "1");
  assert.equal(await address.inputValue(), "2");
  await button("生成预览").click();
  await page.getByRole("heading", { name: "检查导入预览", exact: true }).waitFor();
  const preview = page.getByRole("table", { name: "预览结果", exact: true });
  assert.equal(await preview.getByRole("row").count(), 3);
  assert.equal(await page.getByLabel("源表格").isVisible(), false);
  await button("返回字段映射").click();
  assert.equal(await button("确认导入").isVisible(), false);
  assert.equal(await name.inputValue(), "1");
  await button("返回导入预览").click();
  await preview.waitFor();
  assert.equal(await preview.getByRole("row").count(), 3);
  assert.match(await preview.innerText(), /LBC-\d{4}.*合成表格甲/s);
  assert(!/990101198001013215|18800004567/.test(await preview.innerText()));
  for (const [width, height] of [[1280, 720], [1440, 900]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width, height, deviceScaleFactor: 1, mobile: false,
    });
    assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
    assert(await preview.evaluate(table => table.scrollWidth <= table.parentElement.clientWidth));
    await preview.scrollIntoViewIfNeeded();
    await page.screenshot({ scale: "css", path: join(artifacts, `p2-preview-${width}x${height}.png`) });
  }
  await button("确认导入").click();
  await batchRow("p2-source.csv").getByText("已提交", { exact: true }).waitFor();
  assert.deepEqual(await readFile(source), sourceBytes);
  await go("村民档案");
  await page.getByText("合成表格甲", { exact: true }).waitFor();
  await page.locator("summary").filter({ hasText: "显示列" }).click();
  await page.getByRole("checkbox", { name: "身份证", exact: true }).check();
  await page.getByText("•••• 3215", { exact: true }).waitFor();
  await go("Excel 导入导出");
  await choose(invalid);
  await page.getByLabel("已有模板").selectOption({ label: "合成映射模板" });
  await button("生成预览").click();
  await preview.getByText("疑似重复", { exact: true }).waitFor();
  await preview.getByText("异常", { exact: true }).waitFor();
  assert(await button("确认导入").isDisabled());
  await page.getByRole("button", { name: /^异常 1$/ }).click();
  assert.equal(await preview.getByRole("row").count(), 2);

  const large = await write("p2-cancel.csv", "编号,姓名,身份证,电话\n" +
    Array.from({ length: 5000 }, (_, i) =>
      `C-${i},合成取消${i},9901011980010${String(i).padStart(4, "0")}X,18800004567`).join("\n"));
  await choose(large);
  await page.getByLabel(/^个人档案编号/).waitFor();
  await button("生成预览").click();
  await button("取消任务").click({ timeout: 5000 });
  await page.getByText("表格任务已取消，档案保持原样。", { exact: true }).waitFor();
  assert.equal(await preview.count(), 0);

  await button("导出 XLSX").click();
  await page.getByLabel("编号或名称").fill("00027");
  await page.getByRole("checkbox", { name: "现住址", exact: true }).check();
  assert.equal(await page.getByRole("checkbox", { name: /身份证号码|联系电话/ }).count(), 0);
  const downloadable = page.waitForEvent("download");
  await button("下载 XLSX").click();
  const download = await downloadable;
  assert.equal(download.suggestedFilename(), "村民档案导出.xlsx");
  const path = join(artifacts, "p2-export.xlsx");
  await download.saveAs(path);
  assert.equal((await readFile(path)).subarray(0,4).toString("hex"), "504b0304");

  await button("导入表格").click();
  await showSource();
  await page.getByLabel("档案类型").selectOption("households");
  await button("更换来源").waitFor();
  await choose(households);
  await page.locator(".desk-source-summary").getByText("p2-households.csv", { exact: true }).waitFor();
  assert.equal(await page.getByLabel(/^家庭名称/).inputValue(), "1");
  await button("生成预览").click();
  await preview.getByText("合成表格家庭", { exact: true }).waitFor();
  await button("确认导入").click();
  await batchRow("p2-households.csv").getByText("已提交", { exact: true }).waitFor();
  await batchRow("p2-source.csv").getByRole("button", { name: "撤销批次", exact: true }).click();
  await button("确认撤销").click();
  await batchRow("p2-source.csv").getByText("已撤销", { exact: true }).waitFor();
  await page.screenshot({ scale: "css", path: join(artifacts, "p2-batches.png") });
  await go("村民档案");
  await page.getByRole("heading", { name: "档案列表", exact: true }).waitFor();
  await page.getByText("合成表格甲", { exact: true }).waitFor({ state: "hidden" });
  assert.deepEqual(await readFile(legacy), legacyBytes);
  const automatic = await write("p2-roster-no-numbers.csv",
    "序号,登记姓名,公民身份号码,手机号码,现住址\n1,合成直导甲,990101198001013223,18800004568,合成甲住址\n2,合成直导乙,,,合成乙住址\n");
  const automaticBytes = await readFile(automatic);
  await go("导入村民名册");
  await choose(automatic);
  await preview.getByText("合成直导甲", { exact: true }).waitFor();
  assert.match(await preview.innerText(), /LBC-\d{4}.*合成直导甲/s);
  assert(!/990101198001013223|18800004568/.test(await preview.innerText()));
  await button("确认导入").click();
  await page.getByText("已导入：新增 2 条，更新 0 条。", { exact: true }).waitFor();
  await go("返回村民档案");
  await page.getByText("合成直导乙", { exact: true }).waitFor();
  await go("导入村民名册");
  await choose(automatic);
  await preview.getByText("无变化", { exact: true }).waitFor();
  await preview.getByText("疑似重复", { exact: true }).waitFor();
  assert(await button("确认导入").isDisabled());
  assert.deepEqual(await readFile(automatic), automaticBytes);
  await go("返回村民档案");
  console.log("P2 direct resident import: automatically mapped roster without internal numbers, masked preview, two records persisted, unsafe repeat blocked");
  console.log("P2: XLS sheet selection, CSV manual mapping and saved template, masked preview, conflict/invalid filter, 5,000-row task cancellation, XLSX download, household import, batch undo, source bytes unchanged");
}

export async function verifySpreadsheetReopen(page) {
  await goModule(page, "村民档案");
  await page.getByText("合成直导甲", { exact: true }).waitFor();
  await goModule(page, "Excel 导入导出");
  await page.getByRole("button", { name: "导入批次", exact: true }).click();
  await page.getByRole("row").filter({ hasText: "p2-source.csv" }).getByText("已撤销", { exact: true }).waitFor();
  await page.getByRole("row").filter({ hasText: "p2-households.csv" }).getByText("已提交", { exact: true }).waitFor();
  console.log("P2: committed and reverted batch states survived native restart");
}
