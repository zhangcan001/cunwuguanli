import { goModule, goLink } from "../p0/module-nav.mjs";

import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function verifyCollective(page, artifacts, cdp) {
  const button = name => page.getByRole("button", { name, exact: true });
  const dialog = page.getByRole("dialog");
  const inDialog = name => dialog.getByRole("button", { name, exact: true });
  const field = name => dialog.getByLabel(name);
  const table = name => page.getByRole("table", { name, exact: true });
  const row = value => page.getByRole("row").filter({ hasText: value });
  const go = name => goLink(page, name);
  const close = () => inDialog("关闭").click();
  const create = () => button("新增记录").click();
  async function fill(data) {
    for (const [label, value] of data) await field(label).fill(value);
  }
  async function save(value, name) {
    await inDialog("保存记录").click();
    await dialog.waitFor({ state: "hidden" });
    if (value) await table(name).getByText(value, { exact: true }).first().waitFor();
  }
  async function lookup(name, code) {
    await inDialog("选择" + name).click();
    await field("搜索" + name).fill(code);
    const list = field("匹配的" + name);
    const item = list.getByRole("option", { name: new RegExp(code + "$") });
    await item.waitFor({ state: "attached" });
    await list.selectOption(await item.getAttribute("value"));
  }
  async function inspect(value) {
    await row(value).getByRole("button", { name: "查看", exact: true }).click();
    await dialog.waitFor();
  }

  await go("土地管理");
  await create();
  await fill([[/^地块编号/,"P4-L01"],[/^地块名称/,"合成北坡地块"],[/^地块位置/,"合成村北"],[/^土地类型/,"旱地"],[/^面积/,"165.039"]]);
  await field(/^地块状态/).selectOption("active");
  await save("165.039","地块档案列表");
  await inspect("合成北坡地块");
  await inDialog("查看承包流转与租赁").click();
  await create();
  await lookup("家庭档案","P1-H02");
  await fill([[/^合同编号/,"P4-TD01"],[/^合同开始/,"2026-03-01"],["合同截止","2027-03-01"],[/^合同金额/,"299.01"]]);
  await field(/^合同类型/).selectOption("transfer");
  await field(/^合同状态/).selectOption("active");
  await save("299.01","承包流转与租赁列表");
  await table("承包流转与租赁列表").getByText("合成新户",{exact:true}).waitFor();
  await table("承包流转与租赁列表").getByText("合成北坡地块",{exact:true}).waitFor();
  await page.getByLabel("名称或编号").fill("P4-TD01");
  await button("查询").click();
  await table("承包流转与租赁列表").getByText("P4-TD01",{exact:true}).waitFor();
  await cdp.send("Emulation.setDeviceMetricsOverride", {width:1280,height:720,deviceScaleFactor:1,mobile:false});
  assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
  await page.screenshot({scale:"css",path:join(artifacts,"batch3-land.png")});
  await inspect("P4-TD01");
  await inDialog("合成北坡地块").click();
  await dialog.getByRole("heading",{name:/合成北坡地块 · P4-L01/}).waitFor();
  await inDialog("返回上条记录").click();
  await dialog.getByRole("heading",{name:/P4-TD01 · 合成北坡地块/}).waitFor();
  await close();
  assert.equal(await page.getByLabel("名称或编号").inputValue(),"P4-TD01");
  await button("宅基地").click();
  await create();
  await lookup("个人档案","LBC-0001");
  await fill([[/^宅基地编号/,"P4-ZD"],[/^宅基地位置/,"合成居住处"],[/^面积/,"8.015"]]);
  await field(/^宅基地状态/).selectOption("active");
  await save("8.015","宅基地列表");
  console.log("P4 land: exact m², linked household transfer contract, resident homestead");

  await go("集体三资");
  await button("批量导入").click();
  const fund=join(artifacts,"p4-funds.csv");
  const source=Buffer.from(
    "发生日期,收支方向,收支类别,收支摘要,金额（元）,凭证号\n"+
    "2026-06-02,收入,维护,合成维护入账,100.01,00001\n"+
    "2026-06-04,支出,维护,合成维护支出,120.03,00002\n"+
    "2026-06-05,收入,租金,合成其他类别,200.00,00003\n"+
    "2026-07-01,收入,维护,合成其他月份,500.00,00004\n");
  await writeFile(fund,source);
  await field("集体事务源表格").setInputFiles(fund);
  await inDialog("生成导入预览").click();
  const preview=table("导入预览");
  await preview.getByText("新增",{exact:true}).first().waitFor();
  assert.equal(await preview.getByText("新增",{exact:true}).count(),4);
  await inDialog("确认导入").click();
  await dialog.getByText("批次已导入。",{exact:true}).waitFor();
  await close();
  await page.getByLabel("收支类别").fill("维护");
  await page.getByLabel("起始日期").fill("2026-06-01");
  await page.getByLabel("截止日期").fill("2026-06-30");
  await button("查询").click();
  const metrics=page.getByRole("region",{name:"查询统计",exact:true});
  await metrics.getByText("-20.02",{exact:true}).waitFor();
  assert.equal(await table("资金收支列表").getByRole("row").count(),3);
  assert.deepEqual(await readFile(fund),source);
  const exportEvent=page.waitForEvent("download");
  await page.locator(".desk-action-menu > summary").click();
  await button("导出 XLSX").click();
  const download=await exportEvent;
  assert.equal(download.suggestedFilename(),"资金收支导出.xlsx");
  const exported=join(artifacts,"p4-funds-filtered.xlsx");
  await download.saveAs(exported);
  assert.equal((await readFile(exported)).subarray(0,4).toString("hex"),"504b0304");
  for (const [width,height] of [[1280,720],[1440,900]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
    assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
    await page.screenshot({ scale:"css",path:join(artifacts,"p4-funds-"+width+"x"+height+".png") });
  }
  await button("三资凭证明细核对").click();
  const reconciliation = page.getByRole("region", { name:"三资凭证明细核对", exact:true });
  await reconciliation.waitFor();
  assert.equal(await table("资金收支列表").isVisible(), false);
  await reconciliation.getByLabel("精确凭证号").fill("00001");
  await button("核对明细").click();
  await reconciliation.getByText(/共 1 组凭证/).waitFor();
  await reconciliation.locator("summary").filter({ hasText:"00001" }).click();
  await reconciliation.getByRole("link",{name:/合成维护入账/}).waitFor();
  const voucherDownload = page.waitForEvent("download");
  await button("导出核对明细 XLSX").click();
  assert.equal((await voucherDownload).suggestedFilename(),"三资凭证明细核对.xlsx");
  await page.screenshot({ scale:"css",path:join(artifacts,"desk-voucher.png") });
  await button("返回资金收支").click();
  await metrics.getByText("-20.02",{exact:true}).waitFor();
  assert.equal(await page.getByLabel("收支类别").inputValue(), "维护");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width:1280, height:720, deviceScaleFactor:1, mobile:false });
  await page.screenshot({ scale:"css",path:join(artifacts,"p4-funds-1280x720.png") });
  await button("三资凭证明细核对").click();
  await reconciliation.getByRole("link", {name:/合成维护入账/}).click();
  await dialog.getByRole("heading", {name:"合成维护入账", exact:true}).waitFor();
  await close();
  await metrics.getByText("-20.02",{exact:true}).waitFor();
  await button("集体资产").click();
  await create();
  await fill([[/^资产编号/,"P4-A01"],[/^资产名称/,"合成设备甲"],[/^资产类型/,"设施"],["资产原值（元）","516.98"]]);
  await field(/^资产状态/).selectOption("active");
  await save("合成设备甲","集体资产列表");
  await button("集体资源").click();
  await create();
  await fill([[/^资源编号/,"P4-R01"],[/^资源名称/,"合成资源甲"],[/^资源类型/,"建材"],[/^数量$/,"12.005"],["数量单位","吨"]]);
  await field(/^资源状态/).selectOption("active");
  await save("12.005","集体资源列表");
  await button("三资合同").click();
  await create();
  await fill([[/^合同编号/,"P4-C01"],[/^合同名称/,"合成资产租用合同"],[/^合同类型/,"租赁"],[/^合同对方/,"合成经营户"],
    [/^合同开始/,"2026-06-01"],["合同金额（元）","550.09"]]);
  await field(/^合同状态/).selectOption("active");
  await save("合成资产租用合同","三资合同列表");
  await inspect("合成资产租用合同");
  await inDialog("查看合同资产与资源关联").click();
  await create();
  await lookup("关联资产","P4-A01");
  await save("合成设备甲","合同资产与资源关联列表");
  await create();
  await lookup("关联资源","P4-R01");
  await save("合成资源甲","合同资产与资源关联列表");
  assert.equal(await table("合同资产与资源关联列表").getByRole("row").count(),3);
  await inspect("合成设备甲");
  assert.equal(await inDialog("编辑记录").count(),0);
  await close();
  console.log("P4 collective: four-row import, period and category reconciliation, precise separate asset/resource links");

  await go("村务治理");
  await page.locator(".desk-auxiliary > summary").click();
  await button("责任区域").click();
  await create();
  await fill([[/^区域编号/,"P4-Q01"],[/^区域名称/,"合成道路巡查区"],["责任范围","巡查排水设施"]]);
  await field(/^区域状态/).selectOption("active");
  await save("合成道路巡查区","责任区域列表");
  await button("事件和问题").click();
  await create();
  await fill([[/^事件编号/,"P4-E01"],[/^事件标题/,"合成道路事项"],[/^事件类别/,"公共维护"],[/^受理日期/,"2026-06-03"]]);
  await lookup("责任区域","P4-Q01");
  await field(/^办理状态/).selectOption("active");
  await save("合成道路事项","事件和问题列表");
  await inspect("合成道路事项");
  await inDialog("查看事件处理历史").click();
  await create();
  await fill([[/^处理日期/,"2026-06-04"],[/^处理环节/,"现场核查"],[/^处理记录/,"合成现场处理说明"]]);
  await save("现场核查","事件处理历史列表");
  await button("返回来源记录").click();
  await dialog.getByRole("heading",{name:/合成道路事项/}).waitFor();
  const details = dialog.getByRole("region",{name:"关联业务"});
  await details.getByRole("button",{name:"查看事件处理历史",exact:true}).waitFor();
  await cdp.send("Emulation.setDeviceMetricsOverride", { width:1280, height:720, deviceScaleFactor:1, mobile:false });
  await page.screenshot({ scale:"css",path:join(artifacts,"desk-governance-detail.png") });
  await close();
  await table("事件和问题列表").getByText("合成道路事项",{exact:true}).waitFor();
  assert.equal(await button("责任区域").isVisible(), false);
  await page.screenshot({ scale:"css",path:join(artifacts,"desk-governance.png") });
  await button("纠纷调解及回访").click();
  await create();
  await fill([[/^调解编号/,"P4-D01"],[/^纠纷类别/,"合成咨询事项"],[/^受理日期/,"2026-06-05"],
    [/^纠纷说明/,"合成按需调解说明"],["计划回访日期","2026-06-12"]]);
  await lookup("来源事件","P4-E01");
  await field(/^调解状态/).selectOption("active");
  await save("P4-D01","纠纷调解及回访列表");
  await inspect("P4-D01");
  await inDialog("查看调解过程与回访记录").click();
  await create();
  await fill([[/^处理日期/,"2026-06-12"],[/^调解或回访类型/,"回访"],[/^过程记录/,"合成回访过程"]]);
  await save("回访","调解过程与回访记录列表");
  console.log("P4 governance: area and event, history, linked case and revisit");

  await go("村级工程项目");
  await button("新建项目档案").click();
  await fill([[/^项目名称/,"合成排水工程"],[/^项目金额/,"15950.08"]]);
  assert.equal(await dialog.locator("input").count(),2);
  await inDialog("保存记录").click();
  const project=page.locator(".workbench-record-detail");
  await project.getByRole("heading",{name:"项目资料",exact:true}).waitFor();
  const contents=Buffer.from("synthetic engineering acceptance attachment");
  const packageBytes=Buffer.alloc(9*1024*1024,65);
  await project.getByLabel(/选择归档资料/).setInputFiles([
    { name:"p4-acceptance.txt",mimeType:"text/plain",buffer:contents },
    { name:"p4-full-set.bin",mimeType:"application/octet-stream",buffer:packageBytes }
  ]);
  await project.getByText("已归档 2 件资料。",{exact:true}).waitFor();
  await project.getByRole("heading",{name:"合成排水工程",exact:true}).waitFor();
  const projectFiles = project.getByRole("table",{name:"有效项目资料"});
  assert.deepEqual(await projectFiles.getByRole("columnheader").allTextContents(), ["原文件 / 大小", "归档时间", "操作"]);
  await projectFiles.getByText("p4-full-set.bin", { exact: false }).waitFor();
  await page.screenshot({ scale:"css", path:join(artifacts, "sample-project.png") });
  for (const [name, bytes] of [["p4-acceptance.txt",contents],["p4-full-set.bin",packageBytes]]) {
    const row=project.locator(".archive-file").filter({hasText:name});
    await row.waitFor();
    const requested=page.waitForEvent("download");
    await row.getByRole("button",{name:"导出副本",exact:true}).click();
    const copy=await requested;
    const copied=join(artifacts,name);
    await copy.saveAs(copied);
    assert.deepEqual(await readFile(copied),bytes);
  }
  await project.getByRole("button",{name:"返回项目列表",exact:true}).click();
  const projectTable=table("工程档案列表");
  assert.deepEqual(await projectTable.getByRole("columnheader").allTextContents(),["项目名称","项目金额（元）","操作"]);
  for (const [query,result] of [["15950.09","暂无符合条件的记录。"],["15950.08","合成排水工程"],["排水","合成排水工程"]]) {
    await page.getByLabel("项目名称或金额").fill(query);
    await button("查询").click();
    await projectTable.getByText(result,{exact:true}).waitFor();
  }
  await projectTable.getByRole("button", { name:"查看", exact:true }).click();
  await project.getByRole("heading",{name:"项目资料",exact:true}).waitFor();
  await project.getByLabel("按资料文件名查找").fill("full-set");
  assert.equal(await projectFiles.getByText(/acceptance\.txt/).count(), 0);
  await projectFiles.getByText(/full-set\.bin/).waitFor();
  await project.getByRole("button",{name:"返回项目列表",exact:true}).click();
  assert.equal(await page.getByLabel("项目名称或金额").inputValue(), "排水");
  await projectTable.getByText("合成排水工程",{exact:true}).waitFor();
  console.log("P4 engineering: only name and amount, exact amount/name lookup, multi-file archive and byte-for-byte copies");

  await go("村务会议及公开");
  await create();
  await fill([[/^会议编号/,"P4-M01"],[/^会议名称/,"合成公开会议"],[/^会议类型/,"工作会议"],[/^会议日期/,"2026-06-10"],
    [/^会议议题/,"合成设施维护"],["会议结论","合成通过维护计划"]]);
  await field(/^会议状态/).selectOption("completed");
  await save("合成公开会议","会议记录列表");
  assert.equal(await button("参会人员").isVisible(),false);
  await inspect("合成公开会议");
  await dialog.getByRole("region",{name:"关联业务"}).getByRole("button",{name:"新建公开草稿",exact:true}).waitFor();
  await dialog.getByText("只带入来源会议，不复制会议内容，也不会自动公开。",{exact:true}).waitFor();
  await inDialog("查看参会人员").click();
  await create();
  await lookup("个人档案","LBC-0002");
  await field("参会角色").fill("记录员");
  await save("合成乙","参会人员列表");
  await button("会议记录").click();
  await inspect("合成公开会议");
  await inDialog("打印会议记录").click();
  await dialog.getByText("合成乙 · 记录员",{exact:true}).waitFor();
  await dialog.getByText("合成通过维护计划",{exact:true}).waitFor();
  await close();

  await button("会议记录").click();
  await inspect("合成公开会议");
  await inDialog("新建公开草稿").click();
  await dialog.getByRole("heading",{name:"新建公开草稿",exact:true}).waitFor();
  await dialog.getByText("合成公开会议 · 2026-06-10",{exact:true}).waitFor();
  assert.equal(await field(/^公开内容/).inputValue(),"");
  assert.equal(await field(/^公开标题/).inputValue(),"");
  assert.equal(await field(/^公开状态/).count(),0);
  assert.equal(await field("公开日期").count(),0);
  await page.screenshot({path:join(artifacts,"meeting-public-draft.png"),scale:"css"});
  await close();
  await table("村务公开列表").getByText("暂无符合条件的记录。",{exact:true}).waitFor();

  await button("会议记录").click();
  await inspect("合成公开会议");
  await inDialog("新建公开草稿").click();
  await fill([[/^公开编号/,"P4-DRAFT01"],[/^公开标题/,"合成独立公开草稿"],[/^公开类别/,"村务"],
    [/^公开内容/,"手动填写的可公开内容"]]);
  await inDialog("保存公开草稿").click();
  await page.getByText("公开草稿已保存，仅保存在本机。",{exact:true}).waitFor();
  await row("合成独立公开草稿").getByText("草拟中",{exact:true}).waitFor();
  await inspect("合成独立公开草稿");
  await dialog.getByText("合成公开会议",{exact:true}).waitFor();
  await dialog.getByText("手动填写的可公开内容",{exact:true}).waitFor();
  assert.equal(await dialog.getByText("合成通过维护计划",{exact:true}).count(),0);
  assert.equal(await inDialog("打印公开材料").count(),0);
  await inDialog("合成公开会议").click();
  await dialog.getByRole("heading",{name:/合成公开会议 · 2026-06-10/}).waitFor();
  await inDialog("返回上条记录").click();
  await dialog.getByRole("heading",{name:/合成独立公开草稿 · P4-DRAFT01/}).waitFor();
  await close();

  await button("村务公开").click();
  await create();
  await fill([[/^公开编号/,"P4-N01"],[/^公开标题/,"合成村务公告"],[/^公开类别/,"村务"],
    ["公开日期","2026-06-11"],[/^公开内容/,"合成公开资料仅供离线验收"]]);
  await lookup("来源会议","P4-M01");
  await field(/^公开状态/).selectOption("published");
  await save("合成村务公告","村务公开列表");
  await cdp.send("Emulation.setDeviceMetricsOverride", {width:1280,height:720,deviceScaleFactor:1,mobile:false});
  assert(await page.evaluate(() => document.documentElement.scrollWidth === innerWidth));
  await page.screenshot({scale:"css",path:join(artifacts,"batch3-meetings.png")});
  await inspect("合成村务公告");
  await inDialog("打印公开材料").click();
  const print = page.getByRole("dialog", {name:"打印预览", exact:true});
  await print.getByText("合成公开资料仅供离线验收",{exact:true}).waitFor();
  await page.emulateMedia({media:"print"});
  assert.equal(await page.locator("#root").evaluate(el=>getComputedStyle(el).display),"none");
  assert(await print.getByRole("table").isVisible());
  await page.emulateMedia({media:null});
  await close();
  console.log("P4 meetings/publicity: participants, unpublished meeting-derived draft, cancelled draft not saved, and existing print preview");
}

export async function verifyCollectiveReopen(page) {
  await goModule(page, "集体三资");
  await page.getByRole("button",{name:"合同资产与资源关联",exact:true}).click();
  const links=page.getByRole("table",{name:"合同资产与资源关联列表",exact:true});
  await links.getByText("合成设备甲",{exact:true}).waitFor();
  await links.getByText("合成资源甲",{exact:true}).waitFor();
  await goModule(page, "村级工程项目");
  await page.getByRole("row").filter({hasText:"合成排水工程"}).getByRole("button",{name:"查看",exact:true}).click();
  const project=page.locator(".workbench-record-detail");
  await project.getByText("p4-acceptance.txt · 1 KiB",{exact:true}).waitFor();
  await project.getByText("p4-full-set.bin · 9216 KiB",{exact:true}).waitFor();
  await project.getByRole("button",{name:"返回项目列表",exact:true}).click();
  const dialog=page.getByRole("dialog");
  console.log("P4: contract links and engineering attachment survived native restart");
  await goModule(page, "村务会议及公开");
  await page.getByRole("row").filter({hasText:"合成公开会议"}).getByRole("button",{name:"查看",exact:true}).click();
  await dialog.getByRole("button",{name:"查看村务公开",exact:true}).click();
  const draft=page.getByRole("row").filter({hasText:"合成独立公开草稿"});
  await draft.getByText("草拟中",{exact:true}).waitFor();
  await draft.getByRole("button",{name:"查看",exact:true}).click();
  await dialog.getByText("手动填写的可公开内容",{exact:true}).waitFor();
  await dialog.getByText("合成公开会议",{exact:true}).waitFor();
  await dialog.getByRole("button",{name:"关闭",exact:true}).click();
  console.log("P4: the original meeting still leads to its saved local draft after restart");
}
