import assert from "node:assert/strict";

export async function checkWorkflows(browser, width, css, script) {
  const page = await browser.newPage({ viewport: { width, height: 720 }, reducedMotion: "reduce" });
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<div id="root" data-workflows></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    const fit = async (target) => {
      const [width, scroll] = await target.evaluate((node) => [node.clientWidth, node.scrollWidth]);
      assert.ok(width > 0 && scroll <= width + 1, "content width " + scroll + " in " + width);
    };
    const control = (name) => page.getByRole("button", { name, exact: true });
    await page.getByText("Needs you (2)", { exact: true }).click();
    await fit(page.locator("#root"));
    const search = page.getByLabel("Search workflow runs");
    await search.fill("Inspect release");
    await search.press("Enter");
    await page.keyboard.press("j");
    await page.getByText("Read plan 1", { exact: false }).waitFor();
    await page.keyboard.press("l");
    await page.getByText("thread 1", { exact: true }).waitFor();
    await control("Definitions").click();
    await page.getByRole("dialog", { name: "Workflow definitions" }).waitFor();
    await fit(page.locator('[data-slot="dialog-body"]'));
    assert.equal(await control("Review steps").isDisabled(), true);
    await page.getByRole("textbox", { name: "Branch" }).fill("example");
    await control("Review steps").click();
    await page.getByText("review example", { exact: true }).waitFor();
    await control("Load older runs").click();
    await page.getByText("older", { exact: true }).waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}
