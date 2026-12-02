import { useEffect, useRef, useState } from "react";
import type { PDFDocumentLoadingTask, PDFDocumentProxy, PDFPageProxy, RenderTask } from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { bytesOf } from "./files";
import { systemPrint, withPrintSurface } from "./printing";

export type PdfPrint = { title: string; attachment: string };

function renderPage(sheet: PDFPageProxy, node: HTMLCanvasElement) {
  const context = node.getContext("2d");
  if (!context) throw Error("Canvas is unavailable");
  const size = sheet.getViewport({ scale: 1 });
  if (!(size.width > 0 && size.height > 0) || !Number.isFinite(size.width + size.height)) {
    throw Error("Invalid PDF page size");
  }
  const viewport = sheet.getViewport({ scale: Math.min(1.5, 960 / size.width, 1380 / size.height) });
  node.width = Math.max(1, Math.ceil(viewport.width));
  node.height = Math.max(1, Math.ceil(viewport.height));
  // PDF.js AnnotationMode.DISABLE. Only document page content is rendered.
  return sheet.render({ canvasContext: context, viewport, annotationMode: 0 });
}

async function printPdf(book: PDFDocumentProxy, print: PdfPrint, signal: AbortSignal) {
  const pages = document.createElement("div");
  const pageCanvas = document.createElement("canvas");
  const urls: string[] = [];
  try {
    for (let number = 1; number <= book.numPages; number++) {
      if (signal.aborted) return;
      const sheet = await book.getPage(number);
      await renderPage(sheet, pageCanvas).promise;
      const blob = await new Promise<Blob | null>(resolve => pageCanvas.toBlob(resolve));
      if (!blob) throw Error("PDF page cannot be converted for printing");
      const url = URL.createObjectURL(blob);
      urls.push(url);
      const image = new Image();
      image.className = "office-rendered-pdf-page";
      image.src = url;
      await image.decode();
      pages.append(image);
    }
    if (!signal.aborted) {
      await withPrintSurface(pages, () => systemPrint(print.title, "document", print.attachment));
    }
  } finally {
    pageCanvas.width = 0;
    for (const url of urls) URL.revokeObjectURL(url);
  }
}

export function PdfPreview({ data, label, print }: { data: string; label: string; print?: PdfPrint }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [book, setBook] = useState<PDFDocumentProxy>();
  const [page, setPage] = useState(1);
  const [rendered, setRendered] = useState(0);
  const [failure, setFailure] = useState("");
  const [printing, setPrinting] = useState<AbortController>();
  const [printMessage, setPrintMessage] = useState("");
  const [printFailure, setPrintFailure] = useState("");

  useEffect(() => () => printing?.abort(), [printing]);

  async function requestPrint() {
    if (!book || !print || printing) return;
    const operation = new AbortController();
    setPrinting(operation);
    setPrintFailure("");
    setPrintMessage("");
    try {
      await printPdf(book, print, operation.signal);
      if (!operation.signal.aborted) setPrintMessage("已请求系统打印。");
    } catch {
      if (!operation.signal.aborted) setPrintFailure("此 PDF 无法在应用内打印，可下载原文件后打印。");
    } finally {
      if (!operation.signal.aborted) setPrinting(undefined);
    }
  }

  useEffect(() => {
    let current = true;
    let loading: PDFDocumentLoadingTask | undefined;
    void import("pdfjs-dist/legacy/build/pdf.mjs").then(({ GlobalWorkerOptions, getDocument }) => {
      if (!current) return;
      GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
      loading = getDocument({
        data: bytesOf(data),
        isEvalSupported: false,
        enableXfa: false,
        maxImageSize: 16_000_000,
        canvasMaxAreaInBytes: 16_000_000,
      });
      return loading.promise;
    }).then(pdf => {
      if (current && pdf) setBook(pdf);
    }).catch(() => {
      if (current) setFailure("此 PDF 无法预览，可下载到本地查阅。");
    });
    return () => {
      current = false;
      void loading?.destroy().catch(() => {});
    };
  }, [data]);

  useEffect(() => {
    if (!book) return;
    let current = true;
    let drawing: RenderTask | undefined;
    setFailure("");
    void book.getPage(page).then(async sheet => {
      const node = canvas.current;
      if (!current || !node) return;
      drawing = renderPage(sheet, node);
      await drawing.promise;
      if (current) setRendered(page);
    }).catch(() => {
      if (current) setFailure("此页 PDF 无法预览，可下载原文件查阅。");
    });
    return () => {
      current = false;
      drawing?.cancel();
    };
  }, [book, page]);

  return <section className="office-pdf" aria-label={label}>
    {book && <div className="special-pager">
      <button type="button" disabled={page <= 1} onClick={() => setPage(page - 1)}>上一页</button>
      <span>第 {page} / {book.numPages} 页</span>
      <button type="button" disabled={page >= book.numPages} onClick={() => setPage(page + 1)}>下一页</button>
      {print && <button type="button" disabled={!!printing} onClick={() => void requestPrint()}>打印 PDF</button>}
    </div>}
    {printFailure && <p className="special-alert" role="alert">{printFailure}</p>}
    {(printMessage || printing) && <p className="office-pdf-status" role="status">{printMessage || "正在准备全部 PDF 页面…"}</p>}
    {failure ? <p className="special-alert" role="alert">{failure}</p> :
      rendered !== page && <p className="office-pdf-status" role="status">正在加载 PDF 第 {page} 页…</p>}
    <canvas ref={canvas} hidden={rendered !== page || !!failure} aria-label={"PDF 第 " + page + " 页"} />
  </section>;
}
