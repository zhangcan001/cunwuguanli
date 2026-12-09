const escape = text => text.replace(/[.*+?^\${}()|[\]\\]/g, "\\$&");

export async function goModule(page, name) {
  const sidebar = page.getByRole("navigation", { name: "业务导航" });
  const link = sidebar.getByRole("link", { name, exact: true });
  if (!(await link.isVisible())) {
    const selector = sidebar.locator("a").filter({ hasText: new RegExp("^" + escape(name) + "$") });
    const section = await selector.evaluate(node => node.closest("section")?.getAttribute("aria-label"));
    await sidebar.getByRole("button", { name: section, exact: true }).click();
  }
  await link.click();
}

export async function goLink(page, name) {
  const sidebar = page.getByRole("navigation", { name: "业务导航" });
  if (await sidebar.locator("a").filter({ hasText: new RegExp("^" + escape(name) + "$") }).count()) {
    await goModule(page, name);
  } else {
    await page.getByRole("link", { name, exact: true }).click();
  }
}
