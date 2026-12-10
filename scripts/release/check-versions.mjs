import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const read = file => readFileSync(new URL("../../" + file, import.meta.url), "utf8");
const json = file => JSON.parse(read(file));
const registry = json("scripts/release/versions.json");

export function checkRelease(releases = registry) {
  const versions = Object.keys(releases);
  const number = /^\d+\.\d+\.\d+$/;
  let previousSchema = 0;
  let previousApp = "";
  for (const app of versions) {
    assert.match(app, number);
    assert(!previousApp || previousApp.localeCompare(app, "en", { numeric: true }) < 0,
      "Release versions must increase");
    assert(Number.isSafeInteger(releases[app]) && releases[app] >= Math.max(previousSchema, 1),
      "Database schema versions must not decrease");
    previousApp = app;
    previousSchema = releases[app];
  }
  const config = json("src-tauri/tauri.conf.json");
  const { version, productName } = config;
  assert(productName.length > 0, "Missing application name");
  assert.equal(config.app.windows.find(window => window.label === "main")?.title, productName);
  assert(read("index.html").includes("<title>" + productName + "</title>"), "Wrong web page title");
  assert(read("scripts/release/village.nsi").includes('!define PRODUCT "' + productName + '"'), "Wrong installer name");
  const npm = json("package-lock.json");
  assert.equal(versions.at(-1), version, "Register the new app version before release");
  for (const [label, value] of [
    ["package.json", json("package.json").version],
    ["package-lock.json", npm.version],
    ["package-lock.json root", npm.packages[""].version],
    ["Cargo.toml", read("src-tauri/Cargo.toml").match(/^\[package\]\s*\nname = "village-management"\s*\nversion = "([^"]+)"/m)?.[1]],
    ["Cargo.lock", read("src-tauri/Cargo.lock").match(/^\[\[package\]\]\s*\nname = "village-management"\s*\nversion = "([^"]+)"/m)?.[1]],
  ]) assert.equal(value, version, label);
  const files = readdirSync(new URL("../../src-tauri/migrations/", import.meta.url))
    .filter(name => /^0*[1-9]\d*_.*\.sql$/.test(name)).sort();
  const actual = [...read("src-tauri/src/database.rs").matchAll(/include_str!\("\.\.\/migrations\/(\d+_[^"]+\.sql)"\)/g)]
    .map(match => match[1]).filter(file => !file.startsWith("000_"));
  assert.deepEqual(actual, files, "Runtime migrations must match numbered migration files in order");
  files.forEach((name, index) => assert.equal(Number(name.split("_")[0]), index + 1));
  assert.equal(releases[version], files.length, "Schema changes require a registered new app version");
  return { version, schema: files.length, productName };
}

const result = checkRelease();
if (process.argv.includes("--self-test")) {
  const { version, schema } = result;
  assert.throws(() => checkRelease({ ...registry, [version]: schema + 1 }), /new app version/);
  assert.throws(() => checkRelease({ ...registry, [version]: 0 }), /Database schema versions must not decrease/);
  assert.throws(() => checkRelease({ ...registry, "0.9.9": schema }), /increase/);
  assert.throws(() => checkRelease({ ...registry, "99.0.0": schema }), /register/i);
}
process.stdout.write(JSON.stringify(result) + "\n");
