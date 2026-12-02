/// <reference lib="esnext.float16" />

declare module "pdfjs-dist/legacy/build/pdf.mjs" {
  export * from "pdfjs-dist";
}
declare module "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url" {
  const localWorkerUrl: string;
  export default localWorkerUrl;
}
