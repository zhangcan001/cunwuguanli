import { readFile, readdir, stat, writeFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { basename, dirname, join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import PizZip from "pizzip";

const [output, sourceZip] = process.argv.slice(2);
if (!output || !sourceZip) throw new Error("Usage: node scripts/release/notices.mjs <output> <source archives zip>");
const { version, productName } = JSON.parse(await readFile(new URL("../../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const actualRoots = new Set();
const fragments = [
  `${productName} ${version} · 第三方许可`,
  "以下清单从锁文件、本机依赖及相应许可文件整理。覆盖 Windows Rust 运行时依赖和前端运行时包。MPL-2.0 组件的对应原始源代码包随附在 third-party-source.zip。文件保留各自的许可证和署名。",
];

const licenseName = /^(licen[cs]es?|copying|notice|copyright)(?:[._-]|$)/i;
async function noticeFiles(base) {
  const found = [];
  for (const entry of (await readdir(base,{withFileTypes:true})).sort((a,b) => a.name.localeCompare(b.name,"en"))) {
    if (!licenseName.test(entry.name)) continue;
    const path = join(base,entry.name);
    if (entry.isFile()) found.push(path);
    else if (entry.isDirectory()) {
      const contents = await readdir(path,{withFileTypes:true});
      for (const item of contents.sort((a,b) => a.name.localeCompare(b.name,"en"))) {
        if(item.isFile()) found.push(join(path,item.name));
      }
    }
  }
  return found;
}

async function section({title,spdx,link,base,extra=[]}) {
  const unique = resolve(base);
  if(actualRoots.has(unique)) return;
  actualRoots.add(unique);
  const files = (await noticeFiles(base)).concat(extra);
  if (!files.length) throw new Error("No local or supplied upstream license text for "+title);
  fragments.push("\n==== "+title+" ====\n依赖许可声明  "+(spdx||"见许可正文")+(link ? "\n来源  "+link : ""));
  for(const file of [...new Set(files)]) {
    if ((await stat(file)).isFile()) {
    fragments.push("\n-- "+basename(file)+" --\n"+(await readFile(file,"utf8")).trim());
    }
  }
}

const lock = JSON.parse(await readFile("package-lock.json","utf8"));
for (const [path,descriptor] of Object.entries(lock.packages)) {
  if (!path || descriptor.dev || /\/node_modules\/@napi-rs\/canvas(?:-|$)/.test("/"+path)) continue;
  let manifest;
  try { manifest = JSON.parse(await readFile(join(path,"package.json"),"utf8")); }
  catch(error) {
    if (error.code === "ENOENT" && descriptor.optional) continue;
    throw error;
  }
  const link = typeof manifest.repository === "object" ? manifest.repository.url : manifest.repository;
  await section({
    title:manifest.name+" "+manifest.version+" (npm)",
    spdx:typeof manifest.license === "object" ? manifest.license.type : manifest.license,
    link,base:path,
    extra:manifest.name==="isarray"?[join(path,"README.md")]:[],
  });
}

const cargo = spawnSync("cargo",[
  "metadata","--manifest-path","src-tauri/Cargo.toml","--format-version","1","--locked","--offline",
  "--filter-platform","x86_64-win7-windows-msvc",
],{encoding:"utf8",maxBuffer:24*1024*1024});
if (cargo.status !== 0) throw new Error(cargo.stderr || "Cannot inspect locked Rust dependencies");
const metadata = JSON.parse(cargo.stdout);
const packages = new Map(metadata.packages.map(pkg=>[pkg.id,pkg]));
const nodes = new Map(metadata.resolve.nodes.map(node=>[node.id,node]));
const root = metadata.resolve.root;
const seen = new Set([root]);
const pending = [root];
const runtime = [];
while(pending.length) {
  const node = nodes.get(pending.pop());
  for(const dep of node.deps) {
    if(seen.has(dep.pkg) || !dep.dep_kinds.some(kind=>kind.kind === null)) continue;
    seen.add(dep.pkg);
    pending.push(dep.pkg);
    runtime.push(packages.get(dep.pkg));
  }
}
runtime.sort((a,b)=>a.name.localeCompare(b.name,"en") || a.version.localeCompare(b.version,"en"));
const cargoLock=(await readFile("src-tauri/Cargo.lock","utf8")).replace(/\r\n/g,"\n");
const vendoredLicenses="scripts/release/licenses";
const mpl="MPL-2.0";
const source=new PizZip();
for(const pkg of runtime) {
  const base = dirname(pkg.manifest_path);
  const extra = pkg.license_file ? [join(base,pkg.license_file)] : [];
  if(pkg.name === "libsqlite3-sys") {
    extra.push(...await noticeFiles(join(base,"sqlcipher")));
  }
  if(pkg.name==="alloc-stdlib")extra.push(join(vendoredLicenses,"alloc-stdlib-BSD.txt"));
  if(pkg.name.startsWith("unic-"))extra.push(join(vendoredLicenses,"unic-APACHE.txt"),join(vendoredLicenses,"unic-MIT.txt"));
  if(["webview2-com","webview2-com-sys","webview2-com-macros"].includes(pkg.name)) {
    extra.push(join(vendoredLicenses,"webview2-rs-MIT.txt"));
  }
  if(pkg.name==="selectors")extra.push(join(vendoredLicenses,"MPL-2.0.txt"));
  if(pkg.license===mpl) {
    const file=pkg.name+"-"+pkg.version+".crate";
    const cache=resolve(base,"..","..","..","cache",basename(dirname(base)),file);
    const entry=cargoLock.split("[[package]]").find(value=>value.includes('name = "'+pkg.name+'"\n')&&value.includes('version = "'+pkg.version+'"\n'));
    const checksum=entry?.match(/checksum = "([a-f0-9]{64})"/)?.[1];
    const bytes=await readFile(cache);
    if (!checksum || createHash("sha256").update(bytes).digest("hex")!==checksum) {
      throw new Error("Cargo archive differs from the locked source for "+file);
    }
    source.file(file,bytes);
  }
  await section({title:pkg.name+" "+pkg.version+" (Rust)",spdx:pkg.license,link:pkg.repository,base,extra});
}

// The vendored C library is linked by a Rust build dependency.
const openssl = metadata.packages.find(pkg=>pkg.name === "openssl-src");
if(!openssl) throw new Error("Cannot locate the bundled OpenSSL sources in Cargo metadata");
const opensslBase=dirname(openssl.manifest_path);
const opensslLicenses=await noticeFiles(join(opensslBase,"openssl"));
if(!opensslLicenses.length) throw new Error("Bundled OpenSSL license files are missing");
await section({
  title:"OpenSSL ("+openssl.version+")",spdx:"Apache-2.0",link:"https://github.com/openssl/openssl",
  base:opensslBase,extra:opensslLicenses,
});
await writeFile(output,"\ufeff"+fragments.join("\n")+"\n","utf8");
await writeFile(sourceZip,source.generate({type:"nodebuffer"}));
console.log("Third-party notices: "+actualRoots.size+" package entries, "+Object.keys(source.files).length+" MPL source archives");
