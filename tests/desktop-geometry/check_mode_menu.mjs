import assert from "node:assert/strict";

// Check the painted SVG coordinate system as well as the target. In WebKit
// a composited opacity transition can shift edges even with a stable layout.
async function checkRailHover(page) {
  const rail = page.locator('[data-slot="app-rail"]');
  const sample = () => rail.evaluate((node) =>
    Array.from(node.querySelectorAll("[data-icon-button]"), (button) => {
      const icon = button.querySelector(":scope > svg");
      const box = button.getBoundingClientRect();
      const glyph = icon.getBoundingClientRect();
      const style = getComputedStyle(icon);
      return {
        label: button.getAttribute("aria-label"),
        box: [box.x, box.y, box.width, box.height],
        glyph: [glyph.x, glyph.y, glyph.width, glyph.height],
        inset: [glyph.x - box.x, glyph.y - box.y, box.right - glyph.right, box.bottom - glyph.bottom],
        paint: icon.getScreenCTM().toString(),
        stroke: parseFloat(style.strokeWidth),
        opacity: style.opacity,
        translate: style.translate,
        padding: getComputedStyle(button).padding,
      };
    }),
  );
  const buttons = rail.locator("[data-icon-button]");
  const before = await sample();
  assert.equal(before.length, 7);
  for (const [i, entry] of before.entries()) {
    const info = JSON.stringify(entry);
    assert.deepEqual(entry.box.slice(2), [30, 30], info);
    assert.equal(entry.padding, "6px", info);
    if (i > 0) assert.equal(entry.stroke, 1.75, info);
    assert.equal(entry.opacity, "1", info);
    assert.equal(entry.translate, "none", info);
    assert.deepEqual(entry.glyph.slice(2), [16, 16], info);
    assert.deepEqual(entry.inset, [7, 7, 7, 7], info);
    await buttons.nth(i).hover();
    assert.deepEqual(await sample(), before);
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    assert.deepEqual(await sample(), before);
    await page.mouse.move(550, 450);
    assert.deepEqual(await sample(), before);
  }
}

export async function checkModeMenu(browser, css, script) {
  const page = await browser.newPage({ viewport: { width: 700, height: 550 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.setDefaultTimeout(3000);
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<div id="root" data-mode-check></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    const button = page.locator('[data-rail-control="mode"] button');
    const hint = page.locator('[data-slot="tooltip-content"]');
    const menu = page.getByRole("menu", { name: "Switch mode" });
    const background = () => button.evaluate((node) => getComputedStyle(node).backgroundColor);
    const idle = await background();
    await checkRailHover(page);
    const away = async () => page.mouse.move(550, 450);
    async function expectIdle(label, reason) {
      await menu.waitFor({ state: "hidden" });
      await away();
      // Wait beyond the normal hint delay, including restoration of Radix focus.
      await page.waitForTimeout(810);
      assert.equal(
        await button.getAttribute("aria-label"),
        "Switch mode, currently " + label,
        reason,
      );
      assert.notEqual(await button.getAttribute("aria-expanded"), "true", reason);
      assert.equal(await button.getAttribute("aria-current"), null, reason);
      assert.notEqual(await button.getAttribute("aria-pressed"), "true", reason);
      assert.equal(await hint.count(), 0, reason + " reopened a tooltip");
      assert.equal(await background(), idle, reason + " left a selected background");
      const visibleFocus = await button.evaluate((node) => {
        if (!node.matches(":focus-visible")) return true;
        const mark = getComputedStyle(node, "::after");
        return mark.content !== "none" && parseFloat(mark.height) > 0;
      });
      assert.ok(visibleFocus, reason + " hid keyboard focus");
    }
    await button.hover();
    assert.equal(await button.evaluate((node) => getComputedStyle(node).borderRadius), "6px");
    await hint.waitFor();
    await button.click();
    await menu.waitFor();
    assert.equal(await button.getAttribute("aria-expanded"), "true");
    await menu.getByRole("menuitemradio", { name: "Shell" }).click();
    await expectIdle("Shell", "pointer selection");
    await button.click();
    await menu.waitFor();
    // Let the portalled dismiss layer finish installing its document listener.
    await menu.evaluate(
      () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
    );
    await page.mouse.click(550, 450);
    await expectIdle("Shell", "click outside");
    await button.press("Enter");
    await menu.waitFor();
    await page.keyboard.press("Escape");
    await expectIdle("Shell", "Escape");
    await button.press("Enter");
    await menu.waitFor();
    await page.waitForFunction(
      () => document.activeElement?.getAttribute("role") === "menuitemradio",
    );
    await page.keyboard.press("End");
    await page.waitForFunction(
      () =>
        document.activeElement?.getAttribute("role") === "menuitemradio" &&
        document.activeElement.textContent.includes("Chat"),
    );
    await page.keyboard.press("Enter");
    await expectIdle("Chat", "keyboard selection");
    await button.hover();
    await hint.waitFor();
    await away();
    await hint.waitFor({ state: "hidden" });
    await expectIdle("Chat", "leaving after a fresh hover");
    await button.hover();
    await hint.waitFor();
    await button.press("F6");
    await page.locator('[data-shell-mode="workbench"]').waitFor();
    await hint.waitFor({ state: "hidden" });
    const mark = await button.boundingBox();
    // A small movement within the same logo is still the previous hover.
    await page.mouse.move(mark.x + mark.width / 2 + 1, mark.y + mark.height / 2);
    await page.waitForTimeout(850);
    assert.equal(await hint.count(), 0, "same hover reopened the tooltip after a shortcut");
    assert.equal(await background(), idle, "same hover restored the solid fill after a shortcut");
    await away();
    await button.hover();
    await hint.waitFor();
    await expectIdle("Studio", "returning to the logo after an external switch");
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}
