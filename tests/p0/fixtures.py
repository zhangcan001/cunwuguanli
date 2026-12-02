"""Create synthetic P0 documents and verify the resulting Chinese PDF."""
import argparse
from pathlib import Path


def build(path):
    from docx import Document
    from docx.enum.text import WD_ALIGN_PARAGRAPH
    from docx.oxml.ns import qn
    from docx.shared import Mm, Pt
    import xlwt

    document = Document()
    section = document.sections[0]
    section.page_width = Mm(210)
    section.page_height = Mm(297)
    section.top_margin = section.bottom_margin = Mm(20)
    section.left_margin = section.right_margin = Mm(22)
    normal = document.styles["Normal"]
    normal.font.name = "DengXian"
    normal.font.size = Pt(11)
    normal.element.get_or_add_rPr().get_or_add_rFonts().set(qn("w:eastAsia"), "等线")

    for number, (label, left, right) in enumerate([
        ("个人证明", "姓名", "档案编号"),
        ("家庭证明", "家庭名称", "家庭编号"),
    ]):
        if number:
            document.add_page_break()
        title = document.add_paragraph()
        title.alignment = WD_ALIGN_PARAGRAPH.CENTER
        run = title.add_run(label)
        run.bold = True
        run.font.size = Pt(22)
        p = document.add_paragraph("兹证明以下为村务技术验证合成资料。")
        p.paragraph_format.space_after = Pt(10)
        table = document.add_table(rows=2, cols=2)
        table.style = "Table Grid"
        table.cell(0, 0).text = left
        table.cell(0, 1).text = right
        if number == 0:
            # Put one template placeholder across two equally styled XML runs.
            target = table.cell(1, 0).paragraphs[0]
            target.add_run("{resident")
            target.add_run("Name}")
            table.cell(1, 1).text = "{archiveNo}"
        else:
            table.cell(1, 0).text = "{householdName}"
            table.cell(1, 1).text = "{householdNo}"
        document.add_paragraph("材料仅用于测试，不涉及真实人员。")
    document.save(path / "template.docx")

    workbook = xlwt.Workbook()
    for title, record, amount in [("人员", "000045", 12.5), ("家庭", "000046", 20.25)]:
        sheet = workbook.add_sheet(title)
        sheet.write(0, 0, "编号")
        sheet.write(0, 1, "金额")
        sheet.write(1, 0, record)
        sheet.write(1, 1, amount)
    workbook.save(str(path / "legacy.xls"))


def verify(path):
    from pypdf import PdfReader

    reader = PdfReader(path / "p0-print.pdf")
    assert len(reader.pages) == 2, f"page count {len(reader.pages)}"
    for page, expected in zip(reader.pages, [
        ("个人证明", "合成人员甲", "P0-R001"), ("家庭证明", "合成家庭乙", "P0-H001"),
    ], strict=True):
        text = "".join(page.extract_text().split())
        for token in expected:
            assert token in text, token
        assert abs(float(page.mediabox.width) - 595.28) < 3
        assert abs(float(page.mediabox.height) - 841.89) < 3
        embedded = []
        for font in page["/Resources"]["/Font"].values():
            face = font.get_object()
            for kind in face.get("/DescendantFonts", [face]):
                descriptor = kind.get_object().get("/FontDescriptor")
                if descriptor and any(key in descriptor.get_object()
                                      for key in ("/FontFile", "/FontFile2", "/FontFile3")):
                    embedded.append(str(face["/BaseFont"]))
        assert len(embedded) >= 2, embedded
        print("Embedded fonts:", ", ".join(embedded))
    print("PDF two A4 pages; extractable Chinese and record numbers on the correct pages")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["build", "verify"])
    parser.add_argument("artifacts", type=Path)
    args = parser.parse_args()
    args.artifacts.mkdir(parents=True, exist_ok=True)
    (build if args.mode == "build" else verify)(args.artifacts)
