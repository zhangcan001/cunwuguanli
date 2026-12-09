import { goModule, goLink } from "../p0/module-nav.mjs";

import assert from "node:assert/strict";
import PizZip from "pizzip";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifySpecialty(page, artifacts, cdp, { deskOnly = false, skipElection = false } = {}) {
  const button = name => page.getByRole("button", { name, exact: true });
  const dialog = page.getByRole("dialog");
  const inDialog = name => dialog.getByRole("button", { name, exact: true });
  const field = name => dialog.getByLabel(name);
  const row = value => page.getByRole("row").filter({ hasText: value });
  const go = name => goLink(page, name);
  const close = () => inDialog("关闭").click();
  const create = () => button("新增记录").click();
  const save = async (value, table) => {
    await inDialog("保存记录").click();
    await dialog.waitFor({ state: "hidden" });
    if (value) {
      const area = table ? page.getByRole("table", { name: table, exact: true }) : page.locator("main");
      await area.getByText(value, { exact: true }).first().waitFor();
    }
  };
  const lookup = async (name, code) => {
    await inDialog("选择" + name).click();
    await field("搜索" + name).fill(code);
    const list = field("匹配的" + name);
    const item = list.getByRole("option", { name: new RegExp(code + "$") });
    await item.waitFor({ state: "attached" });
    await list.selectOption(await item.getAttribute("value"));
  };
  const inspect = async (value) => {
    await row(value).getByRole("button", { name: "查看", exact: true }).click();
    await dialog.waitFor();
  };
  const download = async (name, file) => {
    const promised = page.waitForEvent("download");
    await page.locator(".desk-action-menu > summary").click();
    await button(name).click();
    const result = await promised;
    const target = join(artifacts, file);
    await result.saveAs(target);
    assert.equal((await readFile(target)).subarray(0, 4).toString("hex"), "504b0304");
    return target;
  };

  const preview = async name => {
    for (const [width,height] of [[1440,900],[1280,720]]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", {width,height,deviceScaleFactor:1,mobile:false});
      assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
    }
    await page.screenshot({scale:"css",path:join(artifacts,name)});
  };

  await go("民政对象");
  await page.locator(".desk-action-menu > summary").click();
  await button("管理类别").click();
  await field("稳定代码").fill("p3-demo");
  await field("类别名称").fill("合成测试类别");
  await inDialog("保存类别").click();
  await dialog.getByText("类别已保存。", { exact: true }).waitFor();
  await close();
  await create();
  await lookup("个人档案", "LBC-0001");
  await field(/^对象类别/).selectOption("p3-demo");
  await field(/^政策或项目/).fill("合成政策甲");
  await field(/^认定状态/).selectOption("active");
  await field("申请日期").fill("2026-01-03");
  await field("认定日期").fill("2026-01-05");
  await field("有效期截止").fill("2026-12-30");
  await save("合成政策甲","对象档案列表");
  await inspect("合成政策甲");
  await inDialog("编辑记录").click();
  await field(/^政策或项目/).fill("合成政策复核");
  await save("合成政策复核","对象档案列表");
  await inspect("合成政策复核");
  await field(/选择附件/).setInputFiles({ name: "p3-civil.txt", mimeType: "text/plain", buffer: Buffer.from("synthetic civil attachment") });
  await dialog.getByText("p3-civil.txt · 1 KiB", { exact: true }).waitFor();
  await inDialog("查看复核记录").click();
  await create();
  await field(/^复核日期/).fill("2026-06-05");
  await field(/^复核结果/).fill("续期核对");
  await save("续期核对","复核记录列表");
  await page.getByLabel("已应用筛选").getByText(/关联：合成政策复核/).waitFor();
  await button("返回来源记录").click();
  await dialog.getByRole("heading", { name: /合成政策复核/ }).waitFor();
  await close();
  const civilRows = page.getByRole("table", { name:"对象档案列表", exact:true });
  await civilRows.getByText("合成政策复核", { exact:true }).waitFor();
  assert.equal(await page.getByLabel("已应用筛选").count(), 0);
  assert.equal(await civilRows.getByRole("columnheader", { name:"认定日期", exact:true }).count(), 0);
  await page.locator(".workbench-columns > summary").click();
  await page.getByRole("checkbox", { name:"认定日期", exact:true }).check();
  await civilRows.getByRole("columnheader", { name:"认定日期", exact:true }).waitFor();
  await page.getByRole("checkbox", { name:"认定日期", exact:true }).uncheck();
  await page.locator(".workbench-columns > summary").click();
  await button("更多筛选").click();
  await page.getByLabel("记录范围").waitFor();
  await button("更多筛选").click();
  await cdp.send("Emulation.setDeviceMetricsOverride", { width:1280, height:720, deviceScaleFactor:1, mobile:false });
  assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
  await page.screenshot({ scale:"css", path:join(artifacts,"desk-civil.png") });
  console.log("P3 civil: category, linked case, edit, encrypted attachment, and child review");

  if (!deskOnly) {
    await go("党员管理");
    await button("党组织与支部").click();
    await create();
    await field(/^支部编号/).fill("P3-B01");
    await field(/^支部名称/).fill("合成党支部");
    await field(/^支部状态/).selectOption("active");
    await save("合成党支部","党组织与支部列表");
    await button("党员档案").click();
    await create();
    await lookup("个人档案", "LBC-0001");
    await lookup("所属支部", "P3-B01");
    await field("党员编号").fill("00009");
    await field(/^组织状态/).selectOption("active");
    await save("00009","党员档案列表");
    const partyTable = page.getByRole("table",{name:"党员档案列表",exact:true});
    assert.equal(await partyTable.getByRole("columnheader").first().innerText(),"个人档案");
    assert.equal(await partyTable.getByRole("columnheader",{name:"转正日期"}).count(),0);
    await inspect("00009");
    await inDialog("合成党支部").click();
    await dialog.getByRole("heading",{name:"合成党支部",exact:true}).waitFor();
    await inDialog("返回上条记录").click();
    await dialog.getByRole("heading",{name:/合成甲 · 00009/}).waitFor();
    await close();
    await button("党费记录").click();
    await create();
    await lookup("个人档案", "LBC-0001");
    await field(/^年度/).fill("2026");
    await field(/^月份/).fill("5");
    await field(/^应缴/).fill("20.38");
    await field(/^实缴/).fill("10.13");
    await field("缴费日期").fill("2026-05-04");
    await save("部分缴纳","党费记录列表");
    await preview("batch3-party.png");
    await button("党组织与支部").click();
    await inspect("合成党支部");
    await inDialog("归档记录").click();
    await inDialog("确认归档").click();
    await dialog.getByRole("alert").waitFor();
    assert.match(await dialog.getByRole("alert").innerText(), /引用/);
    await close();
    console.log("P3 party: linked branch and profile, partial party fee, referenced archive blocked");

    await go("妇联工作");
    await button("关爱与服务").click();
    await button("批量导入").click();
    const source = join(artifacts,"p3-women.csv");
    const original = Buffer.from("家庭档案,服务类别,服务日期,服务状态,必要办理说明\nP1-H02,合成关爱事宜,2026-06-08,已完成,合成限定叙述\n");
    await writeFile(source, original);
    await field("专项源表格").setInputFiles(source);
    await inDialog("生成专项预览").click();
    await dialog.getByRole("table", { name: "专项预览", exact: true }).getByText("新增", { exact: true }).waitFor();
    assert(!await dialog.getByRole("table", { name: "专项预览", exact: true }).getByText("合成限定叙述").count());
    await inDialog("确认专项导入").click();
    await dialog.getByText("批次已导入。", { exact: true }).waitFor();
    await dialog.getByText("已提交", { exact: true }).waitFor();
    await close();
    const list = page.getByRole("table", { name: "关爱与服务列表", exact: true });
    await list.getByText("合成关爱事宜", { exact: true }).waitFor();
    await list.getByText("合成新户", { exact: true }).waitFor();
    await preview("batch3-women.png");
    await download("导出 XLSX","p3-women-export.xlsx");
    await button("批量导入").click();
    await inDialog("撤销批次").click();
    await inDialog("确认撤销").click();
    await dialog.getByText("已撤销", { exact: true }).waitFor();
    await close();
    await list.getByText("暂无符合条件的记录。", { exact: true }).waitFor();
    assert.deepEqual(await readFile(source), original);
    console.log("P3 women: family-linked CSV import, filtered XLSX, authenticated undo, original unchanged");

    if (!skipElection) {
      await go("选民管理");
      await create();
      await field(/^届次编号/).fill("P3-X01");
      await field(/^选举届次/).fill("隔离届次");
      await field(/^选举类型/).fill("合成测试");
      await field(/^届次状态/).selectOption("open");
      await save("隔离届次","选举届次列表");
      await inspect("隔离届次");
      await inDialog("查看选民登记").click();
      await create();
      await lookup("个人档案", "LBC-0002");
      await field(/^资格状态/).selectOption("eligible");
      await field(/^登记状态/).selectOption("registered");
      await field("登记日期").fill("2026-06-01");
      await save("合成乙","选民登记列表");
      await button("选举届次").click();
      await inspect("隔离届次");
      await inDialog("打印选民名单").click();
      await dialog.getByRole("table", { name: "隔离届次 · 选民名单", exact: true }).getByText("合成乙", { exact: true }).waitFor();
      assert.equal(await dialog.getByRole("row").count(),2);
      await page.emulateMedia({ media: "print" });
      assert.equal(await page.locator("#root").evaluate(el => getComputedStyle(el).display),"none");
      assert(await dialog.getByRole("table").isVisible());
      await page.emulateMedia({ media: null });
      await close();
      console.log("P3 voters: election-linked registration and minimal print preview");
    }

    await go("计生卫生");
    await button("卫生服务").click();
    await create();
    await lookup("个人档案","LBC-0002");
    await field(/^服务类别/).fill("合成健康随访");
    await field(/^服务日期/).fill("2026-06-01");
    await field("下次随访").fill("2026-06-09");
    await field("必要办理说明").fill("合成仅详情可见信息");
    await field(/^服务状态/).selectOption("active");
    await save("合成健康随访","卫生服务列表");
    assert.equal(await page.getByText("合成仅详情可见信息",{exact:true}).count(),0);
    const services = page.getByRole("table",{name:"卫生服务列表",exact:true});
    assert.equal(await services.getByRole("columnheader").nth(2).innerText(),"下次随访");
    await services.getByText("2026-06-09",{exact:true}).waitFor();
    await preview("batch3-health.png");
    const exported = new PizZip(await readFile(await download("导出 XLSX","p3-health-export.xlsx")));
    const xml = exported.file(/^xl\/(sharedStrings|worksheets\/sheet\d+)\.xml$/).map(entry => entry.asText()).join("");
    assert(xml.includes("合成健康随访"));
    assert(!xml.includes("合成仅详情可见信息"));
    await inspect("合成健康随访");
    await dialog.getByText("合成仅详情可见信息", { exact:true }).waitFor();
    await inDialog("归档记录").click();
    await inDialog("确认归档").click();
    await dialog.waitFor({state:"hidden"});
    await button("更多筛选").click();
    await page.getByLabel("记录范围").selectOption("archived");
    await button("查询").click();
    await page.getByRole("table", { name:"卫生服务列表",exact:true }).getByText("合成健康随访",{exact:true}).waitFor();
    console.log("P3 health: minimal service entry, privacy on list and export, archive and archive filter");

  }

  await go("收缴管理");
  await create();
  await field(/^项目名称/).fill("合成年度收缴");
  await field(/^年度/).fill("2026");
  await field(/^主体类型/).selectOption("household");
  await field(/^默认应缴/).fill("123.45");
  await field(/^项目状态/).selectOption("active");
  await save("合成年度收缴","年度收缴项目列表");
  await inspect("合成年度收缴");
  await inDialog("查看缴费与欠缴").click();
  await create();
  await lookup("家庭档案","P1-H02");
  await field(/^实缴/).fill("23.45");
  await field("缴费日期").fill("2026-06-09");
  await field("收据号").fill("P3-S001");
  await save("P3-S001","缴费与欠缴列表");
  const collection = row("P3-S001");
  await collection.getByText("100.00", { exact: true }).waitFor();
  const kpis = page.getByRole("region", { name:"查询统计", exact:true });
  await kpis.getByText("100.00",{exact:true}).waitFor();
  for (const [width, height] of [[1280,720],[1440,900]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
    await page.screenshot({ scale: "css", path: join(artifacts, "p3-collection-" + width + "x" + height + ".png") });
  }
  await inspect("P3-S001");
  await inDialog("打印收据").click();
  await dialog.getByRole("table", { name:"缴费收据",exact:true }).getByText("P3-S001",{exact:true}).waitFor();
  await close();
  await button("返回来源记录").click();
  await dialog.getByRole("heading",{name:/合成年度收缴/}).waitFor();
  await inDialog("查看欠缴名单").click();
  await page.getByLabel("已应用筛选").getByText("只看欠缴",{exact:true}).waitFor();
  await row("P3-S001").getByText("100.00",{exact:true}).waitFor();
  await cdp.send("Emulation.setDeviceMetricsOverride", { width:1280, height:720, deviceScaleFactor:1, mobile:false });
  await page.screenshot({ scale:"css",path:join(artifacts,"desk-collections.png") });
  console.log("P3 collections: annual household project, exact-cent outstanding balance and receipt preview");
}

export async function verifySpecialtyReopen(page) {
  await goModule(page, "收缴管理");
  await page.getByRole("button", { name:"缴费与欠缴",exact:true }).click();
  await page.getByRole("row").filter({ hasText:"P3-S001" }).getByText("100.00",{exact:true}).waitFor();
  await goModule(page, "民政对象");
  await page.getByRole("row").filter({ hasText:"合成政策复核" }).getByRole("button", { name:"查看",exact:true }).click();
  await page.getByRole("dialog").getByText("p3-civil.txt · 1 KiB", { exact:true }).waitFor();
  await page.getByRole("dialog").getByRole("button", { name: "关闭", exact: true }).click();
  console.log("P3: payment balance and civil attachment survive native restart");
}
