import assert from "node:assert/strict";

export async function checkDensity(browser, css, script) {
  const page = await browser.newPage({
    viewport: { width: 660, height: 580 },
    reducedMotion: "reduce",
  });
  page.setDefaultTimeout(3500);
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<!doctype html><div id="root" data-density-check></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    await page.locator("[data-marks]").waitFor();
    for (const [width, base] of [
      [660, 16],
      [352, 18],
    ]) {
      const ratio = base / 16;
      await page.setViewportSize({ width, height: 650 });
      await page.evaluate((size) => {
        document.documentElement.style.fontSize = size + "px";
      }, base);
      // A reduced-motion transition still lasts one frame on WebKit.
      await page.waitForFunction(
        (base) => parseFloat(getComputedStyle(document.documentElement).fontSize) === base,
        base,
      );
      await page.evaluate(async () => {
        for (let i = 0; i < 4; i++) await new Promise(requestAnimationFrame);
      });
      const check = async (selector, expected, how = "square", count = 1) => {
        const rects = await page.locator(selector).evaluateAll((nodes) =>
          nodes.map((node) => {
            const { width, height } = node.getBoundingClientRect();
            return { width, height, font: parseFloat(getComputedStyle(node).fontSize) };
          }),
        );
        const detail = JSON.stringify({ width, base, selector, rects, expected });
        assert.equal(rects.length, count, detail);
        for (const rect of rects) {
          const factor = how === "font" && !selector.startsWith("[data-form-factor=touch]") ? 1.1 : 1;
          const near = (n) => Math.abs(n - expected * ratio * factor) < 0.2;
          if (how === "font") assert.ok(near(rect.font), detail);
          else {
            assert.ok(near(rect.height), detail);
            if (how === "square") assert.ok(near(rect.width), detail);
          }
        }
      };
      await check(
        "[data-standard] > button, [data-slot=search-field], [data-standard] > input, [data-slot=select-trigger]",
        30,
        "height",
        5,
      );
      await check("[data-standard] > button", 13, "font", 2);
      await check(
        "[data-standard] > button > svg, [data-slot=search-field] > svg",
        18,
        "square",
        3,
      );
      await check("[data-slot=select-trigger] svg", 18);
      await check("[data-marks] > *", 18, "square", 6);
      await check("[data-plates] > *", 18, "square", 4);
      await check("[data-plates] [data-logo-plate]", 18, "square", 3);
      await check("[data-marks] [data-slot=avatar] [data-mark]", 18);
      await check("[data-slot=logo-row-logo] [data-mark]", 18);
      await check("[data-nav-row]", 30, "height", 2);
      await check("[data-nav-row] [data-mark]", 30.8);
      await check("[data-slot=row-tools] button", 24, "height", 2);
      await check("[data-slot=row-tools] [data-icon-button]", 24);
      await check("[data-slot=row-tools] button > svg", 18, "square", 2);
      const padding = await page.locator("[data-slot=row-tools] [data-icon-button]").evaluate((button) => {
        const style = getComputedStyle(button);
        return [style.paddingLeft, style.paddingTop, style.paddingRight, style.paddingBottom];
      });
      for (const side of padding)
        assert.ok(Math.abs(parseFloat(side) - 3 * ratio) < 0.2, JSON.stringify({ padding, ratio }));
      const tint = await page.locator("[data-slot=message-composer]").evaluate((box) => {
        const ctx = document.createElement("canvas").getContext("2d");
        const red = (color) => {
          ctx.clearRect(0, 0, 1, 1);
          ctx.fillStyle = color;
          ctx.fillRect(0, 0, 1, 1);
          return ctx.getImageData(0, 0, 1, 1).data[0];
        };
        const style = getComputedStyle(box);
        const base = red(style.getPropertyValue("--misty-theme-bg"));
        return (red(style.backgroundColor) - base) / (red(style.color) - base);
      });
      assert.ok(Math.abs(tint - 0.03) < 0.005, `Unexpected composer tint ${tint}`);
      await check("[data-slot=status-bar-surface]", 42, "height");
      await check("[data-slot=status-bar-surface] button:not([data-usage-refresh])", 30, "height", 3);
      await check("[data-slot=status-bar-surface] button:not([data-usage-refresh]) > svg", 18, "square", 2);
      if (width === 660) {
        await check("[data-usage-trigger] [data-mark]", 18, "square", 2);
        const trigger = page.locator("[data-usage-trigger]");
        assert.match(await trigger.innerText(), /Used.*42%.*240 credits.*--/s);
        await check("[data-usage-refresh]", 30);
        await check("[data-usage-refresh] svg", 18);
        await check("[data-usage-trigger]", 13, "font");
      }
      const controls = await page.locator(
        "[data-standard] > button:first-child, [data-slot=search-field], [data-standard] > input, [data-slot=select-trigger], [data-nav-row]",
      ).evaluateAll(nodes => nodes.map(node => parseFloat(getComputedStyle(node).paddingLeft)));
      assert.equal(controls.length, 6);
      for (const inset of controls)
        assert.ok(Math.abs(inset - 6 * ratio) < 0.2, JSON.stringify({ controls, ratio }));
      await check("[data-form-factor=touch] button", 15, "font");
      await check("[data-form-factor=touch] button > svg", 18);
      await page.getByRole("button", { name: "Actions" }).click();
      await page.getByRole("menuitem").waitFor();
      await check("[role=menuitem]", 30, "height");
      await check("[role=menuitem] svg", 18);
      await page.keyboard.press("Escape");
      await page.getByRole("menuitem").waitFor({ state: "hidden" });
      assert.ok(
        await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
      );
    }
  } finally {
    await page.close();
  }
}
