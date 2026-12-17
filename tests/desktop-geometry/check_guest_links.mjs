import assert from "node:assert/strict";

export async function checkGuestLinks(browser, width, css, script) {
  const height = width === 330 ? 565 : 680;
  const page = await browser.newPage({ viewport: { width, height }, reducedMotion: "reduce" });
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<div id="root" data-guest-links></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    const dialog = page.getByRole("dialog");
    const button = (name) => page.getByRole("button", { name, exact: true });
    const fits = async () => {
      const [w, h, overflow] = await dialog.evaluate((node) => [
        node.getBoundingClientRect().width,
        node.getBoundingClientRect().height,
        Math.max(
          ...[
            node,
            ...node.querySelectorAll('[data-slot="dialog-body"], [data-slot="dialog-footer"]'),
          ].map((child) => child.scrollWidth - child.clientWidth),
        ),
      ]);
      assert.ok(
        w > 0 && w <= width && h > 0 && h <= height && overflow <= 1,
        JSON.stringify({ w, h, width, height, overflow }),
      );
    };
    await button("Review link").waitFor();
    await fits();
    await page.getByRole("combobox", { name: "Guest access" }).press("Enter");
    await page.getByRole("option", { name: "Read and comment" }).press("Enter");
    await page.getByRole("textbox").fill("Reviewer".repeat(13));
    await button("Review link").press("Enter");
    await page.getByText("Read and comment for 1 hour", { exact: true }).waitFor();
    assert.equal(await button("Back").evaluate((el) => document.activeElement === el), true);
    await fits();
    await page.keyboard.press("Escape");
    await button("Review link").press("Enter");
    await button("Create link").press("Enter");
    await button("Copy guest link").waitFor();
    await fits();
    await button("Copy guest link").press("Enter");
    await page.getByText("Guest link copied", { exact: true }).waitFor();
    await page.getByRole("button", { name: /Revoke Reviewer/ }).press("Enter");
    await fits();
    await button("Revoke link").press("Enter");
    await page.getByText("Read and comment / Revoked", { exact: true }).waitFor();
    await button("Disable links for Space").press("Enter");
    await button("Disable links").waitFor();
    await fits();
    await button("Back").press("Enter");
    await button("Done").press("Escape");
    await page.getByText("Closed", { exact: true }).waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}
