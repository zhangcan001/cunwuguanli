import { goModule } from "../p0/module-nav.mjs";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifyPopulation(page, artifacts) {
  const view = (name) => goModule(page, name);
  const button = (name) => page.getByRole("button", { name, exact: true });
  const title = (name) => page.getByRole("heading", { name, exact: true }).waitFor();
  const chooseRole = (name, role) => page.getByLabel(name + "与户主的关系").selectOption(role);
  const number = "999999200002290019";
  const familyMenu = () => page.locator(".family-manage > summary").click();

  await view("村民档案");
  for (const [name, code] of [["合成甲", "LBC-0001"], ["合成乙", "LBC-0002"]]) {
    await button("新增村民").click();
    const numberField = page.getByRole("textbox", { name: "档案编号", exact: true });
    await numberField.waitFor();
    assert.equal(await numberField.isEditable(), false);
    await page.getByLabel("姓名", { exact: true }).fill(name);
    if (name === "合成甲") {
      await page.getByLabel("身份证号码").fill(number);
      await page.getByLabel("联系电话").fill("000-1234567");
    }
    await button("保存档案").click();
    await title(name);
    await page.locator(".resident-card-no").getByText(code, { exact: true }).waitFor();
    await button("返回村民档案").click();
  }
  await page.getByLabel("姓名、编号、家庭或完整身份证").fill(number);
  await button("查询").click();
  const personLink = page.getByRole("link", { name: "合成甲", exact: true });
  await personLink.waitFor();
  assert(!await page.locator(".desk-filter-values").innerText().then(text => text.includes(number)));
  await personLink.click();
  await title("合成甲");
  const card = page.locator(".resident-card");
  await card.getByText(number, { exact: true }).waitFor();
  assert.equal(await card.locator(".resident-identity-number").innerText(), number);
  assert.match(await page.locator("main").innerText(), /•••• 4567/);
  await button("编辑档案").click();
  await page.getByLabel("现住址").fill("合成测试地址");
  await button("保存档案").click();
  await page.getByText("合成测试地址", { exact: true }).waitFor();
  await page.screenshot({ scale: "css", path: join(artifacts, "p1-resident.png") });
  await button("返回村民档案").click();
  await personLink.waitFor();
  assert.equal(await page.getByLabel("姓名、编号、家庭或完整身份证").inputValue(), number);
  assert.equal(await page.getByRole("link", { name: "合成乙", exact: true }).count(), 0);
  await button("重置").click();
  await page.getByRole("link", { name: "合成乙", exact: true }).waitFor();
  await page.getByLabel("姓名、编号、家庭或完整身份证").fill("合成");
  await button("查询").click();
  await page.locator(".desk-filter-values").getByText("关键词", { exact: true }).waitFor();
  await page.getByRole("link", { name: "合成乙", exact: true }).waitFor();
  await page.screenshot({ scale: "css", path: join(artifacts, "sample-residents.png") });

  await view("家庭档案");
  await button("新增家庭").click();
  await page.getByRole("textbox", { name: "家庭编号", exact: true }).fill("P1-H01");
  await page.getByRole("textbox", { name: "家庭名称", exact: true }).fill("合成原户");
  await button("保存档案").click();
  await title("合成原户");
  const original = page.url();

  await button("调整成员").click();
  await button("查询可选档案").click();
  for (const [name, code, role] of [["合成甲", "LBC-0001", "head"], ["合成乙", "LBC-0002", "child"]]) {
    await button(name + " · " + code).click();
    await chooseRole(name, role);
  }
  await button("保存变更").click();
  await page.getByRole("link", { name: "合成乙", exact: true }).waitFor();

  await familyMenu();
  await button("变更户主").click();
  await chooseRole("合成甲", "parent");
  await chooseRole("合成乙", "head");
  await button("保存变更").click();
  await button("变动记录").click();
  await title("历史成员关系");
  await button("家庭成员").click();

  await familyMenu();
  await button("分户").click();
  await page.getByRole("textbox", { name: "家庭编号", exact: true }).fill("P1-H02");
  await page.getByRole("textbox", { name: "家庭名称", exact: true }).fill("合成新户");
  await page.locator(".archive-member-line").filter({ hasText: "合成乙" }).getByLabel("去向").selectOption("target");
  await chooseRole("合成甲", "head");
  await button("保存变更").click();
  await title("合成新户");
  const newHouse = page.url();

  await page.goto(original);
  await title("合成原户");
  await familyMenu();
  await button("并户").click();
  await page.getByLabel("查找目标家庭").fill("P1-H02");
  await button("查询可选档案").click();
  await button("合成新户 · P1-H02").click();
  await chooseRole("合成甲", "parent");
  await button("保存变更").click();
  await title("合成新户");
  await page.getByRole("link", { name: "合成甲", exact: true }).waitFor();

  const familyTable = page.getByRole("table", { name: "家庭成员", exact: true });
  await familyTable.waitFor();
  assert.equal(await familyTable.getByRole("row").count(), 3);
  assert((await page.locator(".record-heading").boundingBox()).height < 200);
  assert((await familyTable.getByRole("row").last().boundingBox()).y < 540);
  assert.equal(await page.getByRole("region", { name: "综合业务时间轴" }).count(), 0);
  assert.equal(await page.getByRole("heading", { name: "附件", exact: true }).count(), 0);
  await page.screenshot({ scale: "css", path: join(artifacts, "p1-household-members.png") });
  await button("业务时间轴").click();
  const timeline = page.getByRole("table", { name: "业务时间轴", exact: true });
  await timeline.waitFor();
  assert.equal(await timeline.locator("tbody tr td:first-child").first().evaluate(e => getComputedStyle(e).whiteSpace), "nowrap");
  assert(await timeline.evaluate(el => el.getBoundingClientRect().width > el.closest(".family-dossier").clientWidth * 0.84));
  await page.screenshot({ scale: "css", path: join(artifacts, "p1-household-timeline.png") });
  await button("档案附件").click();
  const bytes = Buffer.from("P1 synthetic attachment", "utf8");
  await page.locator('input[type="file"]').setInputFiles({ name: "synthetic.txt", mimeType: "text/plain", buffer: bytes });
  await page.getByText("synthetic.txt · 1 KiB", { exact: true }).waitFor();
  const download = page.waitForEvent("download");
  await button("导出副本").click();
  const saved = await download;
  assert.equal(saved.suggestedFilename(), "synthetic.txt");
  assert.deepEqual(await readFile(await saved.path()), bytes);
  await page.screenshot({ scale: "css", path: join(artifacts, "p1-household.png") });
  return newHouse.split("#")[1];
}
