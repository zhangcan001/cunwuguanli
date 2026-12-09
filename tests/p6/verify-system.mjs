import { goModule } from "../p0/module-nav.mjs";
import assert from "node:assert/strict";
import { readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

const password="P6 portable synthetic password only";
const go=(page,name)=>goModule(page, name);
const click=(area,name)=>area.getByRole("button",{name,exact:true}).click();
const ipc=(page,command,args={})=>page.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
const dialog=(page,name)=>page.getByRole("dialog",{name,exact:true});
const state=(page,mode)=>page.locator('.space-art[data-mode="'+mode+'"]');
const home=page=>page.getByRole("heading",{name:"村务数据核心舱",exact:true});

export async function verifySystem(page, artifacts, session, cdp) {
  await go(page,"首页概览");
  await home(page).waitFor();
  await page.getByText("数据库已打开",{exact:true}).waitFor();
  const totals=await ipc(page,"system_dashboard");
  assert(totals.totals.residents>=2);
  assert(totals.totals.households>=1);
  assert(totals.totals.projects>=1);
  assert(!totals.notices.some(row=>row.kind==="计划完工"));
  assert.equal(await page.getByText("工程项目进度",{exact:true}).count(),0);
  assert.equal(await page.getByRole("link",{name:"查找工程档案",exact:true}).count(),1);
  assert(totals.totals.trend.some(month=>month.some(value=>value!=="0")));
  assert.equal(await page.locator(".space-metric").filter({hasText:"在册人口"}).locator("strong").innerText(),String(totals.totals.residents));
  assert.equal(await page.locator(".space-metric").filter({hasText:"有效家庭"}).locator("strong").innerText(),String(totals.totals.households));
  await page.getByLabel("全局搜索").fill("LBC-0001");
  await click(page,"搜索");
  await page.getByRole("region",{name:"搜索结果"}).getByRole("link",{name:/合成甲/}).click();
  await page.getByRole("region",{name:"合成甲",exact:true}).getByText("LBC-0001",{exact:true}).waitFor();
  await go(page,"首页概览");
  await state(page,"3d").waitFor();
  const composition=[];
  for(const [width,height] of [[1280,720],[1440,900]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
    const layout=await page.evaluate(()=>{
      const rect=selector=>document.querySelector(selector).getBoundingClientRect();
      const stage=rect(".space-stage"), charts=rect(".space-charts"),
        card=rect(".space-metric"), rail=rect(".space-sidebar"), dock=rect(".space-launchers");
      return {
        stageHeightRatio:stage.height/innerHeight,cardWidthRatio:card.width/stage.width,
        chartToStageRatio:charts.height/stage.height,rightToCenterRatio:rail.width/stage.width,
        withinWindow:charts.bottom<=innerHeight+1,horizontalOverflow:document.documentElement.scrollWidth>innerWidth,
        separates:charts.top>=dock.bottom && rail.left>=stage.right,
      };
    });
    assert(layout.stageHeightRatio>=.55,"main stage should use at least 55% of window height");
    assert(layout.cardWidthRatio<=.21,"metric cards must not crowd the central model");
    assert(layout.chartToStageRatio<=.37,"charts should read as a secondary strip");
    assert(layout.rightToCenterRatio<=.23,"the right rail should stay compact");
    assert(layout.withinWindow&&!layout.horizontalOverflow&&layout.separates);
    composition.push({width,height,...layout});
    await page.screenshot({path:join(artifacts,"p6-home-3d-"+width+"x"+height+".png"),scale:"css"});
  }
  await writeFile(join(artifacts,"p6-home-layout.json"),JSON.stringify(composition,null,2));
  const frameStats=await page.evaluate(async()=>{
    const canvas=document.querySelector(".space-canvas canvas");
    const webgl=canvas.getContext("webgl2");
    const detail=webgl.getExtension("WEBGL_debug_renderer_info");
    const samples=await new Promise(resolve=>{
      const values=[];
      let previous=0;
      function frame(at) {
        if(previous)values.push(at-previous);
        previous=at;
        if(values.length>=75)resolve(values.sort((a,b)=>a-b));
        else requestAnimationFrame(frame);
      }
      requestAnimationFrame(frame);
    });
    return {medianMs:samples[37],p95Ms:samples[71],renderer:detail?webgl.getParameter(detail.UNMASKED_RENDERER_WEBGL):"unavailable",
      canvas:[canvas.width,canvas.height]};
  });
  assert(frameStats.canvas[0]>300);
  await writeFile(join(artifacts,"p6-home-metrics.json"),JSON.stringify(frameStats,null,2));
  await click(page,"动画");
  await state(page,"3d-static").waitFor();
  assert.equal(await page.getByRole("button",{name:"动画",exact:true}).getAttribute("aria-pressed"),"false");
  await click(page,"低性能模式");
  await state(page,"2d").waitFor();
  assert.equal(await page.locator(".space-canvas canvas").count(),0);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:720,deviceScaleFactor:1,mobile:false});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth===innerWidth));
  await page.screenshot({path:join(artifacts,"p6-home-2d-1280x720.png"),scale:"css"});
  await click(page,"低性能模式");
  await state(page,"3d-static").waitFor();
  await page.emulateMedia({reducedMotion:"reduce"});
  await state(page,"2d").waitFor();
  await page.emulateMedia({reducedMotion:null});
  await state(page,"3d-static").waitFor();
  assert(await page.locator(".space-canvas canvas").evaluate(canvas=>{
    const extension=canvas.getContext("webgl2").getExtension("WEBGL_lose_context");
    extension?.loseContext();
    return !!extension;
  }));
  await state(page,"2d").waitFor();
  assert.equal(await page.locator(".space-canvas canvas").count(),0);
  await click(page,"动画");
  await state(page,"3d").waitFor();
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});

  await click(page,totals.more?"查看全部待办":"管理待办");
  const notices=dialog(page,"待办事项");
  await notices.getByLabel("待办标题").fill("合成 P6 待办");
  await notices.getByLabel("提醒时间").fill("2026-12-29T14:30");
  await click(notices,"添加待办");
  await notices.getByText("合成 P6 待办",{exact:true}).waitFor();
  await click(notices.locator("li").filter({hasText:"合成 P6 待办"}),"完成");
  await notices.getByLabel("待办状态").selectOption("done");
  await notices.getByText("合成 P6 待办",{exact:true}).waitFor();
  await click(notices,"关闭");
  console.log("P6 home: true record totals and trend, global lookup, reminder completion, animated/still 3D, reduced-motion and context-loss fallback; "+JSON.stringify(frameStats));

  await go(page,"系统设置");
  await page.getByLabel("村委会名称").fill("合成村委会 P6");
  await page.getByLabel("行政区划代码").fill("123456789012");
  await page.getByLabel("办公地址").fill("合成实验室");
  await click(page,"打印偏好");
  await page.getByLabel("默认办公纸张").selectOption("A5");
  await page.getByLabel("首选打印机").fill("隔离测试首选设备");
  await click(page,"首页显示");
  await page.getByLabel("本地备份",{exact:true}).check();
  await click(page,"机构资料");
  assert.equal(await page.getByLabel("办公地址").inputValue(),"合成实验室");
  await page.getByText("有未保存的设置",{exact:true}).waitFor();
  await click(page,"保存设置");
  await page.getByText("系统设置已保存。",{exact:true}).waitFor();
  assert.equal(await page.getByRole("button",{name:"保存设置",exact:true}).isEnabled(),false);
  await click(page,"数据字典");
  await page.getByLabel("类别代码").fill("p6_test_category");
  await page.getByLabel("类别名称").fill("合成 P6 民政类别");
  await click(page,"保存字典项");
  await page.getByRole("table",{name:"民政对象类别"}).getByText("合成 P6 民政类别",{exact:true}).waitFor();
  const choices=await ipc(page,"specialty_categories");
  assert(choices.some(item=>item.code==="p6_test_category"&&item.enabled));
  assert.equal((await ipc(page,"office_print_preferences",{fixed:false})).paper,"A5");
  assert.equal((await ipc(page,"office_print_preferences",{fixed:true})).paper,"A4");
  await click(page,"机构资料");
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:720,deviceScaleFactor:1,mobile:false});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth===innerWidth));
  await page.screenshot({path:join(artifacts,"p6-settings.png"),scale:"css"});
  await go(page,"首页概览");
  await page.getByText("合成村委会 P6",{exact:true}).waitFor();
  await page.getByRole("link",{name:"本地备份",exact:true}).waitFor();
  await page.getByRole("link",{name:"编辑快捷操作",exact:true}).click();
  await page.getByRole("button",{name:"首页显示",exact:true,pressed:true}).waitFor();
  await page.getByLabel("本地备份",{exact:true}).waitFor();

  await go(page,"查询统计");
  await click(page,"查询");
  await page.getByRole("table").first().waitFor();
  await click(page,"预览及打印");
  const paper=dialog(page,"版式和打印预览");
  await click(paper,"生成 PDF");
  await paper.getByRole("region",{name:"PDF 成品预览"}).locator("canvas").waitFor();
  const ready=page.waitForEvent("download");
  await click(paper,"下载 PDF");
  await (await ready).saveAs(join(artifacts,"p6-report-a5.pdf"));
  await click(paper,"关闭");

  await go(page,"数据备份与恢复");
  assert.equal(await page.getByLabel("本地备份时间").isVisible(),false);
  await page.getByText("每日备份计划",{exact:true}).click();
  await page.getByLabel("本地备份时间").fill("00:00");
  await click(page,"保存备份计划");
  await page.getByText("备份计划已保存。",{exact:true}).waitFor();
  await page.getByText("每日备份计划",{exact:true}).click();
  const recovery=page.getByRole("region",{name:"恢复工具",exact:true});
  await recovery.getByRole("button",{name:"恢复备份文件",exact:true}).waitFor();
  assert.equal(await recovery.getByRole("button",{name:"立即备份",exact:true}).count(),0);
  await click(page,"立即备份");
  await page.getByText("本机备份已生成并校验。",{exact:true}).waitFor();
  const manual=page.getByRole("table",{name:"备份历史"}).getByRole("row").filter({hasText:"手动"}).filter({hasText:"本机用户"});
  await click(manual,"校验");
  const verify=dialog(page,"完整性校验");
  await click(verify,"开始校验");
  await verify.getByText("备份完整性检查通过。",{exact:true}).waitFor();
  await click(verify,"关闭");
  await click(page,"创建便携备份");
  const make=dialog(page,"创建便携备份");
  await make.getByLabel("备份密码",{exact:true}).fill(password);
  await make.getByLabel("确认密码").fill(password);
  await click(make,"创建并校验");
  await make.getByText("便携备份已生成并校验。",{exact:true}).waitFor({timeout:30000});
  await click(make,"关闭");

  await page.getByRole("table",{name:"备份历史"}).getByRole("row").filter({hasText:"自动"})
    .getByText("已校验",{exact:true}).waitFor({timeout:40000});
  const entries=await ipc(page,"system_backups",{page:0});
  const portable=entries.find(entry=>entry.protection==="portable_password"&&entry.status==="verified");
  assert(portable);
  const external=join(session,"p6-portable-copy.vmbackup");
  assert.equal(await ipc(page,"system_backup_export",{key:portable.id,fixture:external}),true);
  const packageBytes=await readFile(external);
  assert(packageBytes.subarray(0,6).equals(Buffer.from("VMBAK\x01")));
  const corrupted=join(session,"p6-corrupted.vmbackup");
  packageBytes[packageBytes.length-1]^=1;
  await writeFile(corrupted,packageBytes);
  await assert.rejects(ipc(page,"system_backup_file",{password,fixture:corrupted,apply:true,confirmed:true}),/无法通过验证/);
  await assert.rejects(ipc(page,"system_backup_file",{password:"wrong P6 password sample",fixture:external,apply:true,confirmed:true}),/无法通过验证/);
  assert(!(await readdir(join(session,"data","config"))).includes("active-set"));
  await page.screenshot({path:join(artifacts,"p6-backup.png"),scale:"css"});

  await go(page,"操作历史");
  await page.getByLabel("结果",{exact:true}).selectOption("failure");
  await click(page,"查询");
  await page.getByRole("table",{name:"操作历史"}).getByText("恢复验证失败",{exact:true}).first().waitFor();
  const downloaded=page.waitForEvent("download");
  await click(page,"导出筛选结果");
  await (await downloaded).saveAs(join(artifacts,"p6-history.xlsx"));
  await page.getByText("已应用：失败",{exact:true}).waitFor();
  await page.screenshot({path:join(artifacts,"p6-history.png"),scale:"css"});
  await click(page,"重置");
  await page.getByText("显示全部范围，最新操作在前。",{exact:true}).waitFor();

  await go(page,"首页概览");
  await click(page,"低性能模式");
  await state(page,"2d").waitFor();
  await go(page,"数据备份与恢复");
  const row=page.getByRole("table",{name:"备份历史"}).getByRole("row").filter({hasText:"便携密码"});
  await click(row,"恢复");
  const restore=dialog(page,"恢复数据");
  assert.equal(await restore.getByRole("button",{name:"确认恢复",exact:true}).count(),0);
  await restore.getByLabel("备份密码",{exact:true}).fill(password);
  await click(restore,"开始校验");
  await restore.getByText("备份已校验，尚未恢复。请核对以下信息。",{exact:true}).waitFor({timeout:30000});
  assert(!(await readdir(join(session,"data","config"))).includes("active-set"));
  assert(await restore.getByRole("button",{name:"确认恢复",exact:true}).isDisabled());
  await restore.getByLabel(/确认使用这份备份恢复/).check();
  await click(restore,"确认恢复");
  await restore.getByText("恢复已验证，现有数据保护备份已写入。",{exact:true}).waitFor({timeout:30000});
  await restore.getByRole("button",{name:"重启并启用恢复数据",exact:true}).waitFor();
  await assert.rejects(ipc(page,"system_reminder_add",{title:"禁止写入旧数据",due:""}),/请重启软件/);
  console.log("P6 system: shared dictionary, persisted appearance/shortcuts and print preferences, A5 PDF, automatic and manual backup, portable export, wrong password and tamper rejected, audited restore with guarded writes");
}

export async function verifySystemReopen(page) {
  await go(page,"首页概览");
  await page.getByText("合成村委会 P6",{exact:true}).waitFor();
  assert.equal(await page.getByRole("button",{name:"低性能模式",exact:true}).getAttribute("aria-pressed"),"false");
  await go(page,"数据备份与恢复");
  await page.getByRole("table",{name:"备份历史"}).getByRole("row").filter({hasText:"恢复前保护"})
    .getByText("已校验",{exact:true}).waitFor();
  await go(page,"操作历史");
  await page.getByRole("table",{name:"操作历史"}).getByText("恢复",{exact:true}).first().waitFor();
  console.log("P6 restored process: snapshot settings and resources reopened from the new generation, local safeguard and restore log retained");
}
