import assert from "node:assert/strict";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";
import Docxtemplater from "docxtemplater";
import PizZip from "pizzip";

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.VILLAGE_PLAYWRIGHT_PACKAGE ?? "playwright");
const root = fileURLToPath(new URL(".", import.meta.url));
const artifacts = resolve(process.argv[2] ?? ".p0");
const documentOrigin = "http://127.0.0.1:49152";
const nodeModules = join(root, "node_modules");
const edge = join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe");
const allowedScripts = new Map([
  ["/jszip.min.js", join(nodeModules, "jszip/dist/jszip.min.js")],
  ["/docx-preview.min.js", join(nodeModules, "docx-preview/dist/docx-preview.min.js")],
  ["/mermaid.min.js", join(nodeModules, "mermaid/dist/mermaid.min.js")],
  ["/three-probe.mjs", join(root, "three-probe.mjs")],
  ["/three/build/three.module.js", join(nodeModules, "three/build/three.module.js")],
  ["/three/build/three.core.js", join(nodeModules, "three/build/three.core.js")],
]);
const docPage = "<!doctype html><html lang='zh-CN'><meta charset='utf-8'><body><main></main></body></html>";

await mkdir(artifacts, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, args: ["--no-proxy-server"] });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
try {
  await context.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== documentOrigin) return route.abort();
    const script = allowedScripts.get(url.pathname);
    if (script) return route.fulfill({ path: script, contentType: "text/javascript" });
    if (url.pathname === "/three") {
      return route.fulfill({ path: join(root, "three-probe.html"), contentType: "text/html; charset=utf-8" });
    }
    if (url.pathname === "/doc") {
      return route.fulfill({ body: docPage, contentType: "text/html; charset=utf-8" });
    }
    return route.abort();
  });

  const doc = new Docxtemplater(new PizZip(await readFile(join(artifacts, "template.docx"))), {
    paragraphLoop: true, linebreaks: true,
  });
  const expected = {
    residentName: "合成人员甲", archiveNo: "P0-R001", householdName: "合成家庭乙", householdNo: "P0-H001",
  };
  doc.render(expected);
  const buffer = doc.getZip().generate({ type: "nodebuffer", compression: "DEFLATE" });
  const outputXml = new PizZip(buffer).file("word/document.xml").asText();
  for (const [key, value] of Object.entries(expected)) {
    assert(outputXml.includes(value), key);
    assert(!outputXml.includes("{" + key));
  }
  assert.equal((outputXml.match(/<w:tbl>/g) ?? []).length, 2);
  assert.match(outputXml, /w:val="44"/);
  assert.match(outputXml, /w:type="page"/);
  await writeFile(join(artifacts, "filled.docx"), buffer);

  const word = await context.newPage();
  await word.goto(documentOrigin + "/doc");
  await word.addScriptTag({ url: documentOrigin + "/jszip.min.js" });
  await word.addScriptTag({ url: documentOrigin + "/docx-preview.min.js" });
  await word.evaluate(async (base64) => {
    const data = Uint8Array.from(atob(base64), (value) => value.charCodeAt(0));
    document.body.style.margin = "0";
    await window.docx.renderAsync(data, document.querySelector("main"), undefined, {
      inWrapper: false, breakPages: true, ignoreLastRenderedPageBreak: false,
      experimental: false,
    });
    await document.fonts.ready;
  }, buffer.toString("base64"));
  const docSections = word.locator("section.docx");
  assert.equal(await docSections.count(), 2);
  assert.match(await docSections.nth(0).innerText(), /合成人员甲/);
  assert.match(await docSections.nth(1).innerText(), /合成家庭乙/);
  assert.equal(await word.locator("section.docx table").count(), 2);
  for (let index = 0; index < 2; index++) {
    await docSections.nth(index).screenshot({ path: join(artifacts, `word-page-${index + 1}.png`) });
  }
  await word.addStyleTag({ content: `
    @page { size: A4; margin: 0; }
    @media print {
      body { margin: 0; }
      section.docx { break-after: page; break-inside: avoid; box-shadow: none; overflow: hidden; min-height: 0 !important; height: 296.5mm; box-sizing: border-box; }
      section.docx:last-child { break-after: auto; }
    }`
  });
  await word.pdf({ path: join(artifacts, "p0-print.pdf"), preferCSSPageSize: true, printBackground: true });
  await word.close();
  console.log("DOCX: split-run variables, two styled tables, page break, Chinese preview; PDF emitted");

  const er = await context.newPage();
  await er.goto(documentOrigin + "/doc");
  await er.addScriptTag({ url: documentOrigin + "/mermaid.min.js" });
  const markdown = await readFile(join(root, "../../docs/database/ER图.md"), "utf8");
  const diagrams = Array.from(markdown.matchAll(/```mermaid\n([\s\S]+?)\n```/g), (match) => match[1]);
  assert.equal(diagrams.length, 8);
  const rendered = await er.evaluate(async (code) => {
    window.mermaid.initialize({ startOnLoad: false, securityLevel: "strict" });
    const output = [];
    for (const [index, diagram] of code.entries()) {
      await window.mermaid.parse(diagram);
      output.push((await window.mermaid.render("er-" + index, diagram)).svg);
    }
    return output;
  }, diagrams);
  for (const [index, svg] of rendered.entries()) {
    assert(svg.includes("<svg") && svg.includes("relationship"));
    await writeFile(join(artifacts, `er-${index + 1}.svg`), svg);
  }
  await er.close();
  console.log(`Mermaid: ${diagrams.length} diagrams parsed and rendered`);

  const three = await context.newPage();
  await three.goto(documentOrigin + "/three");
  await three.waitForFunction(() => window.probe, undefined, { timeout: 20_000 });
  const metrics = await three.evaluate(() => window.probe);
  assert.equal(metrics.mode, "3d", JSON.stringify(metrics));
  assert.equal(metrics.samples, 120);
  assert(metrics.draws > 3 && metrics.triangles > 1_000);
  await three.screenshot({ path: join(artifacts, "three-3d.png") });
  await three.evaluate(() => window.loseContext());
  await three.waitForFunction(() => window.probe?.reason?.includes("上下文丢失"));
  assert.equal(await three.locator("canvas").count(), 0);

  await three.goto(documentOrigin + "/three?2d=1");
  await three.waitForFunction(() => window.probe?.reason === "手动 2D 模式");
  assert.equal(await three.locator("canvas").count(), 0);
  await three.screenshot({ path: join(artifacts, "three-2d.png") });
  await three.emulateMedia({ reducedMotion: "reduce" });
  await three.goto(documentOrigin + "/three");
  await three.waitForFunction(() => window.probe?.reason === "系统减少动态效果");
  assert.equal(await three.locator("canvas").count(), 0);
  await three.emulateMedia({ reducedMotion: "no-preference" });
  await three.addInitScript(() => {
    const getContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (type, options) {
      return type === "webgl2" ? null : getContext.call(this, type, options);
    };
  });
  await three.reload();
  await three.waitForFunction(() => window.probe?.reason?.includes("WebGL 不可用"));
  assert.equal(await three.locator("canvas").count(), 0);
  await writeFile(join(artifacts, "three-metrics.json"), JSON.stringify(metrics, null, 2));
  console.log("Three.js:", JSON.stringify(metrics));
  console.log("2D fallback: manual, reduced motion, unavailable WebGL, context loss");
} finally {
  await browser.close();
}
