import assert from "node:assert/strict";

async function snapshot(locator) {
  return locator.evaluate((container) => {
    const boxes = Array.from(
      [
        container,
        ...container.querySelectorAll("button, input, svg, .lib-create-tile, .lib-create-icon"),
      ],
      (node) => {
        const { left, top, width, height } = node.getBoundingClientRect();
        const style = getComputedStyle(node);
        return {
          left,
          top,
          width,
          height,
          padding: style.padding,
          border: style.borderWidth,
          radius: style.borderRadius,
          transform: style.transform,
        };
      },
    );
    return boxes;
  });
}

// Hover the actual target, including child icons, and sample the first frame
// and the settled state. A color or opacity change may never move the icon.
async function expectStable(page, target, label) {
  await page.mouse.move(740, 740);
  const before = await snapshot(target);
  await target.hover();
  assert.deepEqual(await snapshot(target), before, label);
  await target.evaluate(async (node) => {
    await new Promise(requestAnimationFrame);
    await Promise.allSettled(
      node
        .getAnimations({ subtree: true })
        .filter((a) => a instanceof CSSTransition)
        .map((a) => a.finished),
    );
  });
  assert.deepEqual(await snapshot(target), before, label);
  await page.mouse.move(740, 740);
  assert.deepEqual(await snapshot(target), before, label);
}

async function checkSettingsAndDocument(page) {
  const extra = page.locator("[data-extra-check]");
  const rows = extra.locator("[data-slot=settings-row]");
  const settings = await rows.evaluateAll((nodes) =>
    nodes.map((node) => {
      const style = getComputedStyle(node);
      return [style.paddingLeft, style.paddingRight].map((v) => Number(parseFloat(v).toFixed(3)));
    }),
  );
  assert.deepEqual(settings, [
    [6, 6],
    [23.6, 6],
  ]);
  const tile = extra.getByRole("button", { name: "New document" });
  await expectStable(page, tile, "Library Create tile and glyph");
  const before = await snapshot(tile);
  await page.keyboard.press("Tab");
  await tile.focus();
  assert.deepEqual(await snapshot(tile), before, "Library Create keyboard focus");

  const tools = extra.locator(".doc-chrome-toggle-btn, .doc-ribbon-tab");
  assert.equal(await tools.count(), 3);
  for (const button of await tools.all()) {
    const frame = (await snapshot(button))[0];
    assert.equal(frame.radius, "6px");
    assert.equal(await button.evaluate((node) => getComputedStyle(node).paddingInlineStart), "6px");
    await expectStable(page, button, await button.textContent());
  }
  await extra.getByRole("button", { name: "Document menu" }).click();
  const menu = page.getByRole("menuitem", { name: "New page" });
  await menu.waitFor();
  assert.equal((await snapshot(menu))[0].radius, "6px");
  assert.equal(await menu.evaluate((node) => getComputedStyle(node).paddingInlineStart), "6px");
  await page.keyboard.press("Escape");
  await menu.waitFor({ state: "hidden" });

  await extra.getByRole("button", { name: "Choose color" }).click();
  const swatch = page.getByRole("button", { name: "Black", exact: true });
  await swatch.waitFor();
  await swatch.evaluate(async (node) => {
    const popup = node.closest("[role=dialog]");
    if (popup)
      await Promise.allSettled(popup.getAnimations().map((animation) => animation.finished));
  });
  await expectStable(page, swatch, "Document color palette");
  const reset = page.getByRole("button", { name: "Automatic" });
  assert.equal((await snapshot(reset))[0].radius, "6px");
  assert.equal(await reset.evaluate((node) => getComputedStyle(node).paddingInlineStart), "6px");
  await page.keyboard.press("Escape");
  await swatch.waitFor({ state: "hidden" });
}

async function checkConfigurationFields(page) {
  const panel = page.locator("[data-configuration-check]");
  await panel.evaluate((node) => {
    node.hidden = false;
  });
  for (const width of [570, 292, 254]) {
    const sizes = await panel.evaluate((node, w) => {
      node.style.width = w + "px";
      const fields = [...node.querySelectorAll("[data-slot=select-trigger]")].map((button) => {
        const label = button.previousElementSibling;
        const name = label.querySelector("span") ?? label;
        const rect = button.getBoundingClientRect();
        return {
          name: label.textContent,
          shown: label.clientWidth,
          needed: name.scrollWidth,
          width: rect.width,
          height: rect.height,
          right: rect.right,
        };
      });
      const actions = [...node.querySelectorAll("[data-slot=settings-row] button")].map(
        (button) => {
          const area = button.getBoundingClientRect();
          return {
            height: area.height,
            right: area.right,
            top: area.top,
            radius: getComputedStyle(button).borderRadius,
          };
        },
      );
      return { fields, actions };
    }, width);
    const { fields, actions } = sizes;
    assert.deepEqual(
      fields.map((row) => row.name),
      ["Engine", "Access"],
    );
    assert.equal(fields[0].width, fields[1].width);
    if (width === 570) assert.equal(fields[0].width, 176);
    assert.equal(fields[0].right, fields[1].right);
    assert.equal(actions.length, 3);
    assert.equal(actions[0].top, actions[1].top);
    for (const action of actions) assert.deepEqual([action.height, action.radius], [30, "6px"]);
    if (width === 570) assert.equal(actions[1].right, actions[2].right);
    for (const field of fields) {
      assert.equal(field.height, 30);
      assert.ok(field.shown >= field.needed, JSON.stringify({ width, sizes }));
    }
  }
  await panel.evaluate((node) => {
    node.hidden = true;
  });
}

export async function checkControlHover(browser, css, script) {
  const page = await browser.newPage({ viewport: { width: 760, height: 760 } });
  page.setDefaultTimeout(3500);
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<!doctype html><div id="root" data-control-check></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    const sidebar = page.locator("[data-workbench-check]");
    const search = sidebar.getByRole("searchbox");
    await search.waitFor();
    await page.evaluate(() => document.fonts.ready);
    const controls = page.locator(
      "[data-actions] button, [data-controls] :is([data-slot=search-field], [data-slot=input], [data-slot=select-trigger], [role=radio], [data-nav-row], [data-slot=list-row], [data-slot=tree-row])",
    );
    assert.equal(await controls.count(), 11);
    for (const control of await controls.all()) {
      const { name, radius, padding, skipPadding } = await control.evaluate((node) => {
        const style = getComputedStyle(node);
        return {
          name: node.getAttribute("aria-label") || node.textContent || node.dataset.slot,
          radius: style.borderRadius,
          padding: [style.paddingLeft, style.paddingRight].map(parseFloat),
          skipPadding: node.matches("[data-icon-button], [data-slot=tree-row]"),
        };
      });
      assert.equal(radius, "6px", name);
      if (!skipPadding)
        assert.ok(
          padding.every((n) => Math.abs(n - 6) < 0.1),
          JSON.stringify({ name, padding }),
        );
      await expectStable(page, control, name);
    }
    assert.equal(
      await page
        .getByRole("button", { name: "Touch" })
        .evaluate((node) => getComputedStyle(node).borderRadius),
      "11px",
    );
    const view = page.getByRole("button", { name: "View", exact: true });
    await view.click();
    const item = page.getByRole("menuitem", { name: "Current project" });
    await item.waitFor();
    assert.equal(await item.evaluate((el) => getComputedStyle(el).borderRadius), "6px");
    await page.keyboard.press("Escape");
    await item.waitFor({ state: "hidden" });
    await checkSettingsAndDocument(page);
    await checkConfigurationFields(page);

    for (const width of [200, 320]) {
      await sidebar.evaluate((node, size) => (node.style.width = size + "px"), width);
      const row = sidebar.locator("[data-workbench-row]").first();
      const bar = sidebar.locator("[data-workbench-search]");
      assert.equal((await bar.locator("svg.lucide-search").boundingBox()).width, 16);
      assert.equal((await row.locator("svg.lucide-file").boundingBox()).width, 16);
      await expectStable(page, bar, "Workbench search");
      await expectStable(page, row, "Workbench row");
      await search.fill("project");
      await search.blur();
      await expectStable(page, bar, "Workbench search with a clear button");
      await bar.hover();
      const clear = bar.getByRole("button", { name: "Clear search" });
      const filter = bar.getByRole("button", { name: "Filter and sort" });
      for (const action of [clear, filter])
        assert.equal((await action.locator("svg").boundingBox()).width, 16);
      const a = await clear.boundingBox();
      const b = await filter.boundingBox();
      assert.ok(a.x + a.width <= b.x + 0.1, JSON.stringify({ width, a, b }));
      await clear.click();
      assert.equal(await search.inputValue(), "");
    }
  } finally {
    await page.close();
  }
}
