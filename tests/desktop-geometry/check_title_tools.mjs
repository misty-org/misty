import assert from "node:assert/strict";

// Read the element painting each wash, including any scrollport clipping.
// Comparing only the SVG or button boxes would miss a clipped hover background.
async function checkTitlePaint(page) {
  const bar = page.locator('[data-window-toolbar="beside-drawer"]');
  const selected = bar.locator('[data-slot="strip-tab"][data-selected]');
  const other = bar.locator('[data-slot="strip-tab"]:not([data-selected])').first();
  const search = bar.getByRole("button", { name: "Search", exact: true });
  const add = bar.getByRole("button", { name: "New tab", exact: true });
  const close = selected.locator("[data-tab-close]");
  const paint = async (node, hover = true) => {
    if (hover) await node.hover();
    const data = await node.evaluate((el) => {
      const style = getComputedStyle(el);
      const rect = el.getBoundingClientRect();
      let { top, left, right, bottom } = rect;
      for (let parent = el.parentElement; parent; parent = parent.parentElement) {
        const bounds = parent.getBoundingClientRect();
        const { overflowX, overflowY } = getComputedStyle(parent);
        if (overflowX !== "visible") {
          left = Math.max(left, bounds.left);
          right = Math.min(right, bounds.right);
        }
        if (overflowY !== "visible") {
          top = Math.max(top, bounds.top);
          bottom = Math.min(bottom, bounds.bottom);
        }
      }
      return {
        top, bottom, left, right, width: right - left, height: bottom - top,
        radius: style.borderRadius, color: style.backgroundColor, clip: style.backgroundClip,
        opacity: style.opacity, hover: el.matches("[data-slot]:hover"),
      };
    });
    const info = JSON.stringify(data);
    assert.equal(data.hover, hover, info);
    assert.equal(data.clip, "border-box", info);
    assert.equal(data.opacity, "1", info);
    assert.doesNotMatch(data.color, /transparent|rgba\(0, 0, 0, 0\)|\/ 0\)$/, info);
    assert.equal(data.radius, "6px", info);
    return data;
  };
  const find = await paint(search);
  const plus = await paint(add);
  const current = await paint(selected, false);
  const hovered = await paint(other);
  const dismiss = await paint(close);
  assert.equal(find.color, plus.color);
  assert.equal(find.width, 30);
  assert.equal(plus.width, 30);
  for (const face of [find, plus, current, hovered]) {
    assert.equal(face.top, current.top);
    assert.equal(face.bottom, current.bottom);
    assert.equal(face.height, 30);
  }
  assert.equal(dismiss.width, 24);
  assert.equal(dismiss.height, 24);
  assert.ok(dismiss.height < current.height);
  assert.equal(current.right - dismiss.right, 3);
  assert.equal(current.bottom - dismiss.bottom, 3);
  assert.equal(dismiss.top - current.top, 3);
  for (const button of [search, add, close])
    assert.equal(await button.locator("svg").evaluate((svg) => parseFloat(getComputedStyle(svg).strokeWidth)), 1.75);
  const glyph = await close.locator("svg").boundingBox();
  assert.equal(glyph.width, 16);
  assert.equal(glyph.height, 16);
  assert.equal(glyph.x - dismiss.left, 4);
  assert.equal(glyph.y - dismiss.top, 4);
  assert.equal(current.right - glyph.x - glyph.width, 7);
  assert.equal(current.bottom - glyph.y - glyph.height, 7);
}

// Includes portaled Terminal actions. Tab close and audio buttons have their
// own layout inside a tab.
export async function checkTitleTools(page, { terminal = false } = {}) {
  const tools = await page.evaluate(() => {
    const bar = document.querySelector('[data-window-toolbar="beside-drawer"]');
    return Array.from(
      bar.querySelectorAll('[data-icon-button]:not([role="tablist"] *)'),
      (button) => {
        const icon = button.querySelector("svg");
        const frame = button.getBoundingClientRect();
        const glyph = icon.getBoundingClientRect();
        const style = getComputedStyle(button);
        const hit = (x, y) => button.contains(document.elementFromPoint(x, y));
        const cx = frame.left + frame.width / 2;
        const cy = frame.top + frame.height / 2;
        return {
          name: button.getAttribute("aria-label"),
          size: [frame.width, frame.height],
          glyph: [glyph.width, glyph.height],
          stroke: parseFloat(getComputedStyle(icon).strokeWidth),
          radius: style.borderRadius,
          padding: style.padding,
          center: [glyph.left + glyph.width / 2 - cx, glyph.top + glyph.height / 2 - cy],
          left: frame.left,
          right: frame.right,
          hit:
            hit(frame.left + 1, cy) &&
            hit(frame.right - 1, cy) &&
            hit(cx, frame.top + 1) &&
            hit(cx, frame.bottom - 1),
        };
      },
    );
  });
  if (!terminal) {
    const insets = await page.evaluate(() => {
      const shell = document.querySelector('[data-window-toolbar="beside-drawer"]').closest('[data-slot="app-workspace-shell"]');
      const box = (selector) => shell.querySelector(selector).getBoundingClientRect();
      const top = box("[data-window-toolbar]");
      const tab = box('[data-slot="strip-tab"][data-selected]');
      const first = box('[data-slot="strip-tab"][data-selected] [role=tab] svg');
      const last = box('[data-slot="strip-tab"][data-selected] [data-tab-close] svg');
      const frame = box("[data-page-start]");
      const bottom = box('[data-slot="status-bar-surface"]');
      const tools = Array.from(shell.querySelectorAll('[data-slot="status-bar-surface"] button'), (button) => {
        const control = button.getBoundingClientRect();
        const icon = button.querySelector("svg").getBoundingClientRect();
        return [control.y - bottom.y, bottom.bottom - control.bottom, icon.x - control.x,
          icon.y - control.y, control.bottom - icon.bottom];
      });
      return [tab.y - top.y, frame.y - tab.bottom, first.x - tab.x, first.y - tab.y,
        tab.right - last.right, tab.bottom - last.bottom, ...tools.flat()];
    });
    assert.equal(insets.length, 16);
    const expected = [6, 6, 7, 7, 7, 7, 6, 6, 6, 7, 7, 6, 6, 7, 7, 7];
    assert.ok(insets.every((value, i) => Math.abs(value - expected[i]) < 0.1), JSON.stringify(insets));
    const icons = page.locator('[data-window-toolbar] [data-slot="strip-tab"] [role=tab] svg');
    assert.ok(await icons.count());
    for (const icon of await icons.all()) {
      const box = await icon.boundingBox();
      assert.deepEqual([box.width, box.height], [16, 16]);
    }
    await checkTitlePaint(page);
  }
  const width = page.viewportSize().width;
  const info = JSON.stringify({ width, tools });
  const gap = terminal && width <= 464 ? (width <= 368 ? 0 : 2.2) : 4.4;
  const near = (a, b) => Math.abs(a - b) < 0.12;
  const history = ["Back", "Forward", "Search"];
  const actions = ["Switch to Shells", "Continue in Workbench", "Herdr sessions"];
  if (!terminal) history.unshift("Hide the sidebar");
  const find = (name) => tools.find((button) => button.name === name);
  assert.ok(find("New tab"), info);
  for (const button of tools) {
    assert.ok(
      button.size.every((n) => near(n, 30)),
      info,
    );
    assert.ok(
      button.glyph.every((n) => near(n, 16)),
      info,
    );
    assert.ok(
      button.center.every((n) => near(n, 0)),
      info,
    );
    assert.equal(button.stroke, 1.75, info);
    assert.equal(button.radius, "6px", info);
    assert.equal(button.padding, "6px", info);
    // New tab scrolls with the tab list in narrow windows.
    if (button.name !== "New tab" || width > 800) assert.ok(button.hit, info);
  }
  for (const group of terminal ? [history, actions] : [history]) {
    const groupGap = group === history && width > 464 ? 6 : gap;
    assert.ok(group.every(find), info);
    for (let index = 1; index < group.length; index++) {
      assert.ok(near(find(group[index]).left - find(group[index - 1]).right, groupGap), info);
    }
  }
}
