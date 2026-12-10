import { goModule } from "../p0/module-nav.mjs";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";

// Synthetic fixture recognized by the local identity validator.
const syntheticIdentity = "990101198001013215";

const call = (page, command, args = {}) => page.evaluate(([command, args]) =>
  window.__TAURI_INTERNALS__.invoke(command, args), [command, args]);

export async function verifyResidentCard(run, session) {
  const data = join(session, "resident-card");
  let ids;
  await run("resident card placeholders, isolated photo upload and tabs", async (context, page) => {
    const photo = await readFile(new URL("../p0/fixtures/resident-synthetic-photo.jpg", import.meta.url));
    const residents = ["male", "female", "unknown"];
    ids = [];
    for (const [i, gender] of residents.entries()) ids.push(await call(page, "resident_save", { id: null, input: {
      number: "CARD-" + i, name: "合成头像" + i, gender, birthDate: i === 0 ? "1980-01-01" : "", status: "active", registeredAddress: "合成地址",
      currentAddress: "", hukouType: "", hukouStatus: "", residenceStatus: "", educationLevel: "", occupation: "", remarks: "",
      idNumber: i === 0 ? syntheticIdentity : null, phone: null, eventType: "registration", eventDate: null,
    } }));
    for (const [i, status] of [[0, "active"], [1, "transferred"]]) {
      await call(page, "specialty_save", { table: "party_profiles", row: null,
        values: { resident_id: ids[i], status } });
    }
    const ordinary = await call(page, "resident_detail", { id: ids[0] });
    assert.equal(ordinary.cardIdentity, undefined);
    assert.equal(ordinary.idMask, "•••• 3215");
    const pageResult = await call(page, "archive_list", { kind: "residents", query: "", status: "", page: 0 });
    assert.equal(pageResult.rows.find(row => row.id === ids[0]).idMask, "•••• 3215");
    assert(!JSON.stringify(pageResult).includes(syntheticIdentity));
    const nav = () => goModule(page, "村民档案");
    await nav();
    await page.locator("summary").filter({ hasText: "显示列" }).click();
    await page.getByRole("checkbox", { name: "身份证", exact: true }).check();
    await page.getByText("•••• 3215", { exact: true }).waitFor();
    assert.equal(await page.getByText(syntheticIdentity, { exact: true }).count(), 0);
    const card = page.locator(".resident-card");
    for (const [i, variant] of ["male", "female", "neutral"].entries()) {
      await nav();
      await page.getByRole("link", { name: "合成头像" + i, exact: true }).click();
      await card.getByRole("heading", { name: "合成头像" + i, exact: true }).waitFor();
      await card.getByText("LBC-000" + (i + 1), { exact: true }).waitFor();
      assert.equal(await card.locator(".resident-identity-number").innerText(), i === 0 ? syntheticIdentity : "—");
      assert.equal(await card.getByText("党员", { exact: true }).count(), i === 0 ? 1 : 0);
      await card.locator(".resident-portrait-" + variant).waitFor();
      await card.getByText("默认头像 · 非本人", { exact: true }).waitFor();
      if (variant !== "neutral") {
        const colors = await card.locator(".resident-portrait-picture").evaluate(el => {
          const style = getComputedStyle(el);
          return { background: decodeURIComponent(style.backgroundImage), tile: style.backgroundColor };
        });
        assert.match(colors.background, variant === "male" ? /resident-avatar-male|#417DAA/i : /resident-avatar-female|#BB6369/i);
        assert.equal(colors.tile, variant === "male" ? "rgb(230, 241, 249)" : "rgb(250, 236, 234)");
      } else assert.equal(await card.locator(".resident-portrait-picture svg").count(), 1);
      assert.equal((await call(page, "archive_file_list", { kind: "residents", owner: ids[i] })).length, 0);
    }
    await nav();
    await page.getByRole("link", { name: "合成头像0", exact: true }).click();
    await card.getByText(syntheticIdentity, { exact: true }).waitFor();
    await page.getByRole("button", { name: "编辑档案", exact: true }).click();
    const identityInput = page.getByLabel("身份证号码", { exact: true });
    await identityInput.waitFor();
    assert.equal(await identityInput.inputValue(), "");
    assert.equal(await identityInput.getAttribute("placeholder"), "•••• 3215");
    await page.getByRole("button", {name:"取消",exact:true}).click();
    await card.getByText(syntheticIdentity, { exact: true }).waitFor();
    await nav();
    await page.getByRole("link", { name: "合成头像2", exact: true }).click();
    assert.equal(await card.locator(".resident-identity-number").innerText(), "—");
    await page.getByRole("button", { name: "家庭关系", exact: true }).click();
    await page.getByText("暂无家庭关系。", { exact: true }).waitFor();
    await page.getByRole("button", { name: "关联资料", exact: true }).click();
    await page.getByText("暂无附件。", { exact: true }).waitFor();
    await page.getByRole("button", { name: "档案动态", exact: true }).click();
    await page.getByRole("region", { name: "综合业务时间轴" }).waitFor();
    const upload = card.locator('input[type="file"]');
    await upload.setInputFiles({ name: "wrong.jpg", mimeType: "image/jpeg", buffer: Buffer.from("not an image") });
    await card.getByRole("alert").getByText("请选择 JPG 或 PNG 照片。").waitFor();
    assert.equal((await call(page, "archive_file_list", { kind: "residents", owner: ids[2] })).length, 0);
    await upload.setInputFiles({ name: "synthetic.jpg", mimeType: "image/jpeg", buffer: photo });
    await card.getByText("本人照片已保存。", { exact: true }).waitFor();
    await card.getByRole("img", { name: "档案本人照片" }).waitFor();
    const files = await call(page, "archive_file_list", { kind: "residents", owner: ids[2] });
    assert.equal(files.length, 1);
    assert.match(files[0].name, /^本人照片-\d{13}\.jpg$/);
    assert.equal(await call(page, "archive_file_read", { kind: "residents", owner: ids[2], id: files[0].id }), photo.toString("base64"));
    await nav();
    await page.getByRole("link", { name: "合成头像0", exact: true }).click();
    await card.locator(".resident-portrait-male").waitFor();
    const badge = card.locator(".resident-party-badge");
    await badge.waitFor();
    assert.equal((await badge.innerText()).trim(), "党员");
    assert.equal(await badge.getAttribute("title"), "来源：党员档案");
    const cdp = await context.newCDPSession(page);
    for (const width of [980, 1280]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width, height: 720, deviceScaleFactor: 1, mobile: false });
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      const nameBox = await card.locator("#resident-card-name").boundingBox();
      const badgeBox = await badge.boundingBox();
      assert(nameBox && badgeBox && badgeBox.x >= nameBox.x + nameBox.width && badgeBox.y < nameBox.y + nameBox.height);
    }
    const rows = await card.locator(".resident-card-fields > div").evaluateAll(items => items.map(row => {
      const dt = row.querySelector("dt").getBoundingClientRect();
      const dd = row.querySelector("dd").getBoundingClientRect();
      return { top: dt.top, bottom: dt.bottom, right: dt.right, valueLeft: dd.left, valueTop: dd.top, valueWidth: dd.width };
    }));
    assert.equal(rows.length, 5);
    // WebView2 at scaled desktop DPI can report adjoining edges with subpixel float error.
    const epsilon = 0.05;
    assert(rows.every((row, i) => row.valueLeft + epsilon >= row.right && Math.abs(row.valueTop - row.top) < epsilon && row.valueWidth > 200 &&
      (!i || row.top >= rows[i - 1].bottom)), "card fields must be stacked as five distinct label/value rows: " + JSON.stringify(rows));
    await page.screenshot({ path: join(session, "resident-card-synthetic.png") });
  }, { data });
  await run("resident real photo survives reopen without changing other defaults", async (_, page) => {
    await goModule(page, "村民档案");
    await page.getByRole("link", { name: "合成头像2", exact: true }).click();
    await page.getByRole("img", { name: "档案本人照片" }).waitFor();
    assert.equal(await page.getByRole("img", { name: "档案本人照片" }).evaluate(img => img.decode().then(() => img.naturalWidth)), 330);
    assert.equal(await page.getByRole("img", { name: "默认头像，非本人照片" }).count(), 0);
    assert.equal((await call(page, "archive_file_list", { kind: "residents", owner: ids[0] })).length, 0);
  }, { data });
  console.log("Resident card: male, female and neutral defaults, no unsolicited writes, grouped detail screens, validated local upload, cross-record isolation, reopen, 980px/1280px.");
}
