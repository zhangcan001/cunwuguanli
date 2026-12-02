
import Docxtemplater from "docxtemplater";
import PizZip from "pizzip";

export const wordMime = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
export const workbookMime = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
export const pdfMime = "application/pdf";

export function bytesOf(data: string) {
  return Uint8Array.from(atob(data), byte => byte.charCodeAt(0));
}

function templateError(error: unknown): string {
  const value = error as { properties?: { errors?: { properties?: { explanation?: string } }[] } };
  const hints = value?.properties?.errors?.length;
  return hints ? "Word 模板有 " + hints + " 处占位符错误，请核对花括号。" : "无法处理 Word 模板。";
}

export function inspectTemplate(data: string): string[] {
  try {
    const zip = new PizZip(atob(data));
    const namespace = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const keys = new Set<string>();
    for (const name of Object.keys(zip.files)) {
      if (!/^word\/(document|header[^/]*|footer[^/]*|footnotes|endnotes)\.xml$/.test(name)) continue;
      const part = zip.file(name);
      if (!part) continue;
      const xml = new DOMParser().parseFromString(part.asText(), "application/xml");
      for (const paragraph of xml.getElementsByTagNameNS(namespace,"p")) {
        const text = Array.from(paragraph.getElementsByTagNameNS(namespace,"t"), node => node.textContent ?? "").join("");
        for (const match of text.matchAll(/\{([^{}]*)\}/g)) {
          const key = match[1];
          if (!/^[A-Za-z][A-Za-z0-9_]{0,39}$/.test(key) || ["constructor", "prototype"].includes(key)) {
            throw "模板仅支持普通变量，例如 {resident_name}。";
          }
          keys.add(key);
        }
      }
    }
    if (keys.size > 40) throw "模板最多支持 40 个普通变量。";
    // Let the same renderer check placeholder delimiters, including split Word runs.
    new Docxtemplater(zip, { errorLogging: false });
    return [...keys].sort();
  } catch (error) {
    throw typeof error === "string" ? error : templateError(error);
  }
}

export function fillTemplate(data: string, values: Record<string, string>) {
  try {
    const doc = new Docxtemplater(new PizZip(atob(data)), {
      paragraphLoop: false, linebreaks: true, nullGetter: () => "", errorLogging: false,
    });
    doc.render(values);
    return doc.getZip().generate({ type: "base64", compression: "DEFLATE" });
  } catch (error) { throw templateError(error); }
}

const xml = (text: string) => text.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g,"")
  .replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;");

function paragraph(value: string, heading = false) {
  const r = '<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="SimSun"/>' +
    (heading ? '<w:b/><w:sz w:val="34"/>' : '<w:sz w:val="24"/>') + '</w:rPr>';
  return '<w:p><w:pPr><w:spacing w:after="140"/></w:pPr>' + r +
    '<w:t xml:space="preserve">' + xml(value) + '</w:t></w:r></w:p>';
}

export function simpleWord(title: string, lines: string[], columns?: string[], rows?: string[][]) {
  const zip = new PizZip();
  zip.file("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?>' +
    '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' +
    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
    '<Default Extension="xml" ContentType="application/xml"/>' +
    '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>');
  zip.file("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?>' +
    '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' +
    '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>');
  const table = columns && rows ? '<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders>' +
    ['top','left','bottom','right','insideH','insideV'].map(side => '<w:'+side+' w:val="single" w:sz="4" w:color="B8C6D5"/>').join("") +
    '</w:tblBorders></w:tblPr><w:tblGrid>' + columns.map(() => '<w:gridCol w:w="'+Math.floor(9280/columns.length)+'"/>').join("") +
    '</w:tblGrid>' + [columns,...rows].map((row, i) => '<w:tr>' + (i === 0 ? '<w:trPr><w:tblHeader/></w:trPr>' : '') +
      row.map(cell => '<w:tc><w:tcPr/>'+paragraph(cell)+'</w:tc>').join("") + '</w:tr>').join("") + '</w:tbl>' : "";
  zip.file("word/document.xml", '<?xml version="1.0" encoding="UTF-8"?>' +
    '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>' +
    paragraph(title,true) + lines.map(line => paragraph(line)).join("") + table +
    '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1250" w:right="1250" w:bottom="1250" w:left="1250"/></w:sectPr>' +
    '</w:body></w:document>');
  return zip.generate({ type: "base64", compression: "DEFLATE" });
}
