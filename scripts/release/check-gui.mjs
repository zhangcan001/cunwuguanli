import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const path = process.argv[2];
assert(path, "Usage: node scripts/release/check-gui.mjs <desktop-executable>");
const bytes = readFileSync(path);
assert.equal(bytes.readUInt16LE(0), 0x5a4d, "Expected an MZ executable");
const pe = bytes.readUInt32LE(0x3c);
assert.equal(bytes.readUInt32LE(pe), 0x4550, "Expected a Windows PE executable");
assert(bytes.readUInt16LE(pe + 20) >= 70, "Truncated PE optional header");
const optional = pe + 24;
assert([0x10b, 0x20b].includes(bytes.readUInt16LE(optional)), "Invalid PE optional header");
const subsystem = bytes.readUInt16LE(optional + 68);
assert.equal(subsystem, 2, "Desktop application must use the Windows GUI subsystem rather than a console");
console.log(JSON.stringify({ subsystem, windowsGui: true }));
