
export function encodeFile(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject("无法读取选中的文件。");
    reader.onload = () => resolve(String(reader.result).split(",", 2)[1] ?? "");
    reader.readAsDataURL(file);
  });
}

export function saveLocalCopy(name: string, encoded: string, type = "application/octet-stream") {
  const decoded = Uint8Array.from(atob(encoded), byte => byte.charCodeAt(0));
  const url = URL.createObjectURL(new Blob([decoded], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 15_000);
}
