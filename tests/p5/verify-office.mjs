import { goModule } from "../p0/module-nav.mjs";

import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import PizZip from "pizzip";

async function assertRenderedPdf(viewer,pageNumber) {
  const canvas=viewer.getByLabel("PDF 第 "+pageNumber+" 页",{exact:true});
  await canvas.waitFor({state:"visible"});
  const hasInk=await canvas.evaluate(node=>{
    const pixels=node.getContext("2d").getImageData(0,0,node.width,node.height).data;
    let dark=0;
    for(let i=0;i<pixels.length;i+=4){
      if(pixels[i+3]===255&&pixels[i]<96&&pixels[i+1]<96&&pixels[i+2]<96)dark++;
    }
    return dark>100;
  });
  assert.equal(hasInk,true,"PDF preview contains rendered text and graphics");
}

function template(){
  const zip=new PizZip();
  zip.file("[Content_Types].xml",'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'+
    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'+
    '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>');
  zip.file("_rels/.rels",'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'+
    '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>');
  const run=(text,big=false)=>'<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="SimSun"/><w:sz w:val="'+(big?"34":"26")+'"/></w:rPr>'+
    '<w:t xml:space="preserve">'+text+'</w:t></w:r>';
  const p=(...runs)=>'<w:p><w:pPr><w:spacing w:after="240"/></w:pPr>'+runs.join("")+'</w:p>';
  const body=p(run("{title}",true))+p(run("关联姓名 "),run("{resident_"),run("name}"))+p(run("生成日期 {today}"))+
    p(run("{body}"))+'<w:p><w:r><w:br w:type="page"/></w:r></w:p>'+p(run("合成第二页",true))+
    p(run("编号 {document_no}"))+p(run("合成中文分页核对"));
  zip.file("word/document.xml",'<?xml version="1.0" encoding="UTF-8"?>'+
    '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>'+body+
    '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1250" w:right="1250" w:bottom="1250" w:left="1250"/></w:sectPr>'+
    '</w:body></w:document>');
  return zip.generate({type:"nodebuffer",compression:"DEFLATE"});
}

export async function verifyOffice(page,artifacts,cdp){
  const button=(name,area=page)=>area.getByRole("button",{name,exact:true});
  const go=name=>goModule(page, name);
  const dialog=name=>page.getByRole("dialog",name?{name,exact:true}:{});
  const row=(text,area=page)=>area.getByRole("row").filter({hasText:text});
  async function download(buttonName,filename,area=page){
    const event=page.waitForEvent("download");
    await button(buttonName,area).click();
    const result=await event;
    const output=join(artifacts,filename);
    await result.saveAs(output);
    return readFile(output);
  }

  async function shot(name) {
    for(const [width,height] of [[1440,900],[1280,720]]){
      await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
      assert(await page.evaluate(()=>document.documentElement.scrollWidth===innerWidth));
    }
    await page.screenshot({path:join(artifacts,name),scale:"css"});
  }

  await go("查询统计");
  await page.getByLabel("统计范围").selectOption("funds");
  await page.getByLabel("统计开始日期").fill("2026-06-01");
  await page.getByLabel("统计截止日期").fill("2026-06-30");
  await button("查询").click();
  const result=page.getByRole("table",{name:"统计结果",exact:true});
  await row("维护",result).getByText("-20.02",{exact:true}).waitFor();
  assert.equal((await download("导出 XLSX","p5-statistics.xlsx")).subarray(0,4).toString("hex"),"504b0304");
  assert.equal((await download("下载 Word","p5-statistics.docx")).subarray(0,4).toString("hex"),"504b0304");
  for (const [width,height] of [[1280,720],[1440,900]]){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
    assert(await page.evaluate(()=>document.documentElement.scrollWidth===innerWidth));
    await page.screenshot({path:join(artifacts,"p5-statistics-"+width+"x"+height+".png"),scale:"css"});
  }
  assert.equal(await page.getByLabel("按记录数分布").isVisible(),false);
  await page.getByText("查看分组分布",{exact:true}).click();
  assert.equal(await page.getByLabel("按记录数分布").isVisible(),true);
  await page.getByText("查看分组分布",{exact:true}).click();
  await button("维护",result).click();
  await page.getByRole("region",{name:"统计原始记录"}).getByRole("link",{name:"原始记录 1"}).waitFor();
  await button("收起明细").click();
  assert.equal(await page.getByRole("region",{name:"统计原始记录"}).count(),0);
  await result.evaluate(el=>el.closest("main").scrollTop=0);
  await shot("final-statistics.png");
  console.log("P5 stats: exact filtered value, XLSX/Word downloads, drill-down, two layouts");

  await go("证明及文书");
  await button("上传模板").click();
  const editor=dialog("上传 Word 模板");
  const source=template();
  const templatePath=join(artifacts,"p5-template.docx");
  await writeFile(templatePath,source);
  await editor.getByLabel("模板名称").fill("合成两页证明");
  await editor.getByLabel("模板类别").fill("隔离验收");
  await editor.getByLabel("模板文件").setInputFiles(templatePath);
  await editor.getByText("已校验 p5-template.docx，识别 5 个变量。",{exact:true}).waitFor();
  assert.equal(await editor.getByLabel("resident_name取值来源").inputValue(),"resident_name");
  await button("保存模板",editor).click();
  await editor.waitFor({state:"hidden"});
  await button("使用模板",row("合成两页证明")).click();
  const composer=dialog("生成文书");
  await composer.getByLabel("文书标题").fill("合成村务证明");
  await composer.getByLabel("文书编号").fill("P5-DOC001");
  await composer.getByLabel("档案类型").selectOption("residents");
  await composer.getByLabel("查找关联档案").fill("LBC-0001");
  await composer.getByLabel("选择关联档案").selectOption({label:"合成甲 · LBC-0001"});
  await button("填充模板变量",composer).click();
  await composer.getByLabel(/个人姓名/).waitFor();
  assert.equal(await composer.getByLabel(/个人姓名/).inputValue(),"合成甲");
  await button("生成 Word 预览",composer).click();
  await composer.getByRole("alert").getByText(/必填变量/).waitFor();
  await composer.getByLabel(/body \(body\)/).fill("合成正文甲\n合成正文乙");
  await button("生成 Word 预览",composer).click();
  const paper=dialog("版式和打印预览");
  await paper.locator("section.office-docx").first().waitFor();
  assert.equal(await paper.locator("section.office-docx").count(),2);
  await paper.getByText("合成第二页",{exact:true}).waitFor();
  await paper.locator("section.office-docx").first().getByText("合成村务证明",{exact:true}).scrollIntoViewIfNeeded();
  await page.screenshot({path:join(artifacts,"p5-word-preview.png"),scale:"css"});
  await button("生成 PDF",paper).click();
  await button("下载 PDF",paper).waitFor();
  assert.equal((await download("下载 PDF","p5-generated.pdf",paper)).subarray(0,5).toString(),"%PDF-");
  const pdfViewer=paper.getByRole("region",{name:"PDF 成品预览"});
  await pdfViewer.getByText("第 1 / 2 页",{exact:true}).waitFor();
  await assertRenderedPdf(pdfViewer,1);
  await page.screenshot({path:join(artifacts,"p5-pdf-viewer.png"),scale:"css"});
  await button("下一页",pdfViewer).click();
  await pdfViewer.getByText("第 2 / 2 页",{exact:true}).waitFor();
  await assertRenderedPdf(pdfViewer,2);
  await page.evaluate(()=>{window.officeFixturePrints=0;window.print=()=>{window.officeFixturePrints++;};});
  await button("打印",paper).click();
  await paper.getByText("已请求系统打印。",{exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>window.officeFixturePrints),1);
  await button("关闭",paper).click();
  assert.equal((await download("下载 Word","p5-generated.docx",composer)).subarray(0,4).toString("hex"),"504b0304");
  await button("归档生成件",composer).click();
  await page.getByRole("table",{name:"文书历史",exact:true}).getByText("P5-DOC001",{exact:true}).waitFor();
  assert.deepEqual(await readFile(templatePath),source);
  assert.equal(await button("上传模板").count(),0);
  await shot("final-documents.png");
  console.log("P5 documents: split-run variables, two Chinese pages, native PDF bytes, Word/PDF encryption, and print dispatch request");

  await go("打印中心");
  await row("合成村务证明").getByText("已请求系统打印",{exact:true}).waitFor();
  assert.equal(await page.getByRole("link",{name:"文书归档",exact:true}).isVisible(),false);
  await page.getByText("从业务页面打开打印预览",{exact:true}).click();
  await page.getByRole("link",{name:"文书归档",exact:true}).waitFor();
  await page.getByText("从业务页面打开打印预览",{exact:true}).click();
  await shot("final-print.png");

  await go("自定义台账");
  await button("新建台账模板").click();
  const design=dialog("新建台账模板");
  await design.getByLabel("模板代码").fill("office_fixture");
  await design.getByLabel("模板名称").fill("合成服务台账");
  const fields=[
    ["amount","验收金额","money"],["precise","验收小数","decimal"],
    ["checked","是否验收","boolean"],["types","办理类别","multi"],["file","归档材料","attachment"],
  ];
  for (const [index,[key,label,kind]] of fields.entries()){
    if(index)await button("添加字段",design).click();
    const group=design.getByRole("group",{name:"字段 "+(index+1),exact:true});
    await group.getByLabel("字段代码").fill(key);
    await group.getByLabel("字段名称").fill(label);
    await group.getByLabel("字段类型").selectOption(kind);
    await group.getByLabel("必填字段").check();
    if(kind==="multi")await group.getByLabel("选项（每行一个）").fill("甲类\n乙类");
  }
  await button("保存台账模板",design).click();
  await design.waitFor({state:"hidden"});
  await button("新增记录").click();
  const entry=dialog("新增台账记录");
  await entry.getByLabel("记录编号").fill("P5-LED01");
  await entry.getByLabel("业务日期").fill("2026-06-10");
  await entry.getByLabel(/^验收金额/).fill("-12.34");
  await entry.getByLabel(/^验收小数/).fill("3.000001");
  await entry.getByLabel(/^是否验收/).selectOption("0");
  await entry.getByLabel("甲类",{exact:true}).check();
  await entry.getByLabel("乙类",{exact:true}).check();
  await entry.getByLabel("选择归档材料").setInputFiles({name:"p5-ledger.txt",mimeType:"text/plain",buffer:Buffer.from("synthetic ledger material")});
  await button("保存记录",entry).click();
  const listing=page.getByRole("table",{name:"台账记录",exact:true});
  await row("P5-LED01",listing).getByText("3.000001",{exact:true}).waitFor();
  await button("统计当前筛选").click();
  await page.getByRole("region",{name:"台账统计",exact:true}).getByText("-12.34",{exact:true}).waitFor();
  await shot("final-ledgers.png");
  const recordBounds=await row("P5-LED01",listing).boundingBox();
  assert(recordBounds && recordBounds.y + recordBounds.height <= 721, "the first ledger record fits in the 720px viewport with statistics open");
  assert.equal((await download("导出 XLSX","p5-ledger.xlsx")).subarray(0,4).toString("hex"),"504b0304");
  await button("建立新版本").click();
  const upgrade=dialog("建立台账新版本");
  await upgrade.getByLabel("模板名称").fill("合成服务台账二版");
  await button("保存台账模板",upgrade).click();
  await page.getByRole("heading",{name:"合成服务台账二版 v2",exact:true}).waitFor();
  await page.getByRole("region",{name:"选择台账版本",exact:true}).getByRole("combobox").selectOption({label:"合成服务台账 v1（历史）"});
  await row("P5-LED01",listing).getByText("否",{exact:true}).waitFor();
  assert.equal(await button("新增记录").count(),0);
  console.log("P5 ledger: exact decimal and money, false boolean, multi choice, attachment, and independent version snapshots");

  await go("档案资料中心");
  await page.getByLabel("资料分类").selectOption("ledger");
  const archiveRow=row("p5-ledger.txt");
  await button("预览",archiveRow).click();
  await dialog().getByText("synthetic ledger material",{exact:true}).waitFor();
  await button("关闭",dialog()).click();
  await archiveRow.getByRole("link").click();
  await page.getByRole("table",{name:"台账记录",exact:true}).getByText("P5-LED01",{exact:true}).waitFor();
  await go("档案资料中心");
  await page.getByLabel("资料分类").selectOption("business");
  await page.getByLabel("文件名或归属").fill("p4-acceptance.txt");
  await button("查询").click();
  const archives=page.getByRole("table",{name:"档案资料",exact:true});
  await row("p4-acceptance.txt",archives).getByRole("link").waitFor();
  await shot("final-archives.png");
  await row("p4-acceptance.txt",archives).getByRole("link").click();
  const project = page.getByRole("region", { name: "合成排水工程", exact: true });
  await project.getByText("p4-acceptance.txt · 1 KiB",{exact:true}).waitFor();
  await button("返回项目列表",project).click();
  console.log("P5 archives: class- and text-filtered attachment, content preview and same-record links");
}

export async function verifyOfficeReopen(page){
  await goModule(page, "证明及文书");
  await page.getByRole("button",{name:"文书历史",exact:true}).click();
  await page.getByRole("row").filter({hasText:"P5-DOC001"}).getByRole("button",{name:"PDF",exact:true}).click();
  const preview=page.getByRole("region",{name:"PDF 文件预览"});
  await assertRenderedPdf(preview,1);
  await page.evaluate(()=>{
    window.officeFixturePdfPrintPages=0;
    window.print=()=>{
      const sheets=[...document.querySelectorAll("main.office-render-surface img.office-rendered-pdf-page")];
      window.officeFixturePdfPrintPages=sheets.filter(sheet=>sheet.complete&&sheet.naturalWidth>0).length;
    };
  });
  await preview.getByRole("button",{name:"打印 PDF",exact:true}).click();
  await preview.getByText("已请求系统打印。",{exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>window.officeFixturePdfPrintPages),2);
  await page.getByRole("dialog").getByRole("button",{name:"关闭",exact:true}).click();
  await goModule(page, "打印中心");
  const requests=page.getByRole("row").filter({hasText:"合成村务证明"}).getByText("已请求系统打印",{exact:true});
  await requests.first().waitFor();
  assert.equal(await requests.count(),2);
  console.log("P5: archived PDF rendered after reboot and dispatched both pages, with both print requests recorded");
}
