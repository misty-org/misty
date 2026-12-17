import assert from "node:assert/strict";

export async function checkBotRows(page) {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll("#root > *"))
      el.hidden = !el.hasAttribute("data-bot-rows-check");
  });
  const rows = page.locator("[data-bot-rows-check] [data-bot-row]");
  for (const width of [208, 256, 340]) {
    await page.setViewportSize({ width, height: 740 });
    await rows.nth(2).waitFor();
    for (const target of [0, 1, 2]) {
      await rows.nth(target).hover();
      await rows.nth(target).locator("..").focus();
      const rects = await rows.evaluateAll((nodes) =>
        nodes.map((row) => {
          const button = row.closest("[data-nav-row]").getBoundingClientRect();
          const avatar = row.querySelector("[data-bot-avatar]").getBoundingClientRect();
          const glyph = row.querySelector("[data-mark]").getBoundingClientRect();
          const title = row.querySelector("[data-bot-title]").getBoundingClientRect();
          const description = row.querySelector("[data-bot-line]").getBoundingClientRect();
          return {
            button: button.x,
            height: button.height,
            avatar: avatar.x,
            width: avatar.width,
            glyph: glyph.x,
            glyphWidth: glyph.width,
            offset: glyph.top + glyph.height / 2 - button.top - button.height / 2,
            title: title.x,
            description: description.x,
            baseline: title.top - button.top,
          };
        }),
      );
      const detail = JSON.stringify({ width, target, rects });
      assert.equal(rects.length, 3, detail);
      assert.ok(rects[0].glyphWidth > 0 && Math.abs(rects[0].offset) < 1, detail);
      assert.ok(Math.abs(rects[0].width - 24) < 0.1, detail);
      assert.equal(rects[0].glyphWidth, rects[0].width, detail);
      assert.equal(rects[0].glyph, rects[0].avatar, detail);
      assert.equal(rects[0].title, rects[0].description, detail);
      for (const rect of rects.slice(1)) assert.deepEqual(rect, rects[0], detail);
    }
  }
}

export async function checkHoverHints(page) {
  const group = page.locator("[data-bot-rows-check] [data-workbench-bot-group]");
  const settings = group.getByRole("button", { name: "Agent settings" });
  const create = group.getByRole("button", { name: "New thread" });
  const hint = page.locator('[data-slot="tooltip-content"]');
  await page.setViewportSize({ width: 340, height: 740 });
  await page.emulateMedia({ reducedMotion: "no-preference" });
  try {
    await group.locator("[data-bot-avatar]").hover();
    await settings.hover();
    await hint.waitFor({ state: "visible" });
    assert.match(await hint.textContent(), /Agent settings/);
    const through = await hint.evaluate((node) => {
      const rect = node.getBoundingClientRect();
      const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
      return !hit?.closest("[data-radix-popper-content-wrapper]");
    });
    assert.ok(through, "The label should never intercept pointer events");
    await create.hover();
    assert.equal(await hint.count(), 0, "No exit animation or instant second tooltip");
    await hint.waitFor({ state: "visible" });
    assert.match(await hint.textContent(), /New thread/);
    await page.mouse.move(10, 600);
    assert.equal(await hint.count(), 0, "Pointer exit should dismiss the label");
    // Use genuine Tab navigation for :focus-visible, which DOM simulators
    // do not reliably distinguish from pointer-restored menu focus.
    // WebKit on macOS uses Option-Tab to include buttons.
    const nextButton =
      page.context().browser().browserType().name() === "webkit" && process.platform === "darwin"
        ? "Alt+Tab"
        : "Tab";
    await group.locator("[data-nav-row]").focus();
    await settings.waitFor({ state: "visible" });
    await page.keyboard.press(nextButton);
    await hint.waitFor({ state: "visible" });
    assert.match(await hint.textContent(), /Agent settings/);
    await page.keyboard.press("Escape");
    assert.equal(await hint.count(), 0);
    await page.keyboard.press(nextButton);
    await hint.waitFor({ state: "visible" });
    assert.match(await hint.textContent(), /New thread/);
    await create.blur();
    assert.equal(await hint.count(), 0);
  } finally {
    await page.emulateMedia({ reducedMotion: "reduce" });
  }
}

export async function checkBotTools(page) {
  const group = page.locator("[data-bot-rows-check] [data-workbench-bot-group]");
  const more = group.getByRole("button", { name: "Channel actions" });
  const checkSurface = async (state) => {
    const style = await group.evaluate((parent) => {
      const tools = parent.querySelector('[data-slot="row-tools"]');
      const button = parent.querySelector("[data-nav-row]");
      const layers = new Set();
      for (const element of [
        tools,
        button,
        parent.querySelector("[data-bot-avatar]"),
        parent.querySelector("[data-bot-title]"),
      ]) {
        for (let node = element; node !== parent; node = node.parentElement) {
          const layer = getComputedStyle(node);
          if (layer.backgroundImage !== "none") layers.add(layer.backgroundImage);
          if (
            layer.backgroundColor !== "rgba(0, 0, 0, 0)" &&
            layer.backgroundColor !== "transparent"
          )
            layers.add(layer.backgroundColor);
        }
      }
      return {
        group: getComputedStyle(parent).backgroundColor,
        layers: Array.from(layers),
        controls: Array.from(parent.querySelectorAll('[data-slot="row-tools"] button, [data-bot-fold]'), (control) => {
          const rect = control.getBoundingClientRect();
          const glyph = control.querySelector("svg").getBoundingClientRect();
          return [rect.width, rect.height, glyph.width, glyph.height];
        }),
        cover: !!tools.querySelector('[data-slot="row-tools-cover"]'),
        shown: getComputedStyle(tools).visibility,
        gap: tools.getBoundingClientRect().left - button.getBoundingClientRect().right,
      };
    });
    assert.ok(style.group !== "rgba(0, 0, 0, 0)" && style.group !== "transparent", state);
    assert.deepEqual(style.layers, [], state + " should share a single row background");
    assert.equal(style.cover, false, state);
    assert.deepEqual(
      style.controls,
      [
        [24, 24, 16, 16],
        [24, 24, 16, 16],
        [24, 24, 16, 16],
        [24, 24, 14, 14],
      ],
      state,
    );
    assert.equal(style.shown, "visible", state + JSON.stringify(style));
    assert.ok(style.gap >= -0.5, state + " tools must not obscure the label");
    return style.group;
  };
  for (const theme of ["dark", "light"]) {
    await page.evaluate((name) => (document.documentElement.dataset.theme = name), theme);
    for (const width of [208, 256, 340]) {
      await page.setViewportSize({ width, height: 740 });
      await group.locator("[data-bot-avatar]").hover();
      await more.waitFor({ state: "visible" });
      const fill = await checkSurface("selected row");
      await more.hover();
      assert.equal(await checkSurface("actions hovered"), fill);
      await more.focus();
      await page.mouse.move(10, 660);
      assert.equal(await checkSurface("actions focused"), fill);
      await more.click();
      await page.getByRole("menuitem", { name: "Edit channel" }).waitFor();
      await page.mouse.move(10, 670);
      assert.equal(await checkSurface("actions menu open"), fill);
      await page.keyboard.press("Escape");
      await page.getByRole("menu").waitFor({ state: "hidden" });
    }
  }
}
