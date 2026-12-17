import assert from "node:assert/strict";

export async function checkSidebar(page) {
  const root = page.locator("[data-sidebar-check]");
  await page.setViewportSize({ width: 1856, height: 780 });
  await root.evaluate((root) => {
    for (const item of root.parentElement.children) item.hidden = item !== root;
  });
  const action = (name) => root.getByRole("button", { name, exact: true }).dispatchEvent("click");
  const stable = async (side, mode, railWidth, animate = false, reverse = false) => {
    const values = await root.evaluate(
      async (root, { side, mode, railWidth, animate, reverse }) => {
        const find = (selector) => root.querySelector(selector);
        const left = side === "left";
        const shell = find("[data-shell-side]");
        shell.dataset.shellMode = mode;
        const edge = find("[data-shell-edge]");
        const drawer = find(".misty-sidebar-drawer");
        const panel = find("[data-sidebar-panel]");
        const tab = find("[role=tabpanel]");
        const fold = Array.from(root.querySelectorAll("button")).find(
          (item) => item.textContent === "Fold",
        );
        const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
        await frame();
        await frame();
        const initialWidth = drawer.getBoundingClientRect().width;
        if (animate) fold.click();
        const samples = [];
        let flipped = false;
        let elapsed = 0;
        const start = performance.now();
        do {
          await frame();
          elapsed = performance.now() - start;
          const box = edge.getBoundingClientRect();
          const mask = getComputedStyle(edge, "::after");
          const seam = left ? box.left : innerWidth - box.right;
          const railEdge = left ? mask.borderTopLeftRadius : mask.borderTopRightRadius;
          const bottomEdge = left ? mask.borderBottomLeftRadius : mask.borderBottomRightRadius;
          const join = panel.getBoundingClientRect();
          const content = tab.getBoundingClientRect();
          const mismatch = Math.abs(left ? join.right - content.left : join.left - content.right);
          const hiddenMasks = [tab, find(".misty-workspace-tabs .misty-pane-frame")].every(
            (element) =>
              ["::before", "::after"].every(
                (pseudo) => getComputedStyle(element, pseudo).content === "none",
              ),
          );
          samples.push({
            width: drawer.getBoundingClientRect().width,
            rounded:
              seam === railWidth &&
              mask.content !== "none" &&
              parseFloat(railEdge) >= 13 &&
              parseFloat(bottomEdge) === parseFloat(railEdge) &&
              getComputedStyle(edge).pointerEvents === "none" &&
              hiddenMasks,
            seam,
            railEdge,
            bottomEdge,
            mismatch,
            visible: getComputedStyle(panel).visibility,
          });
          if (reverse && !flipped && elapsed > 115) {
            flipped = true;
            fold.click();
          }
        } while (animate && elapsed < (reverse ? 485 : 350));
        await frame();
        const shadows = ["[data-slot=app-rail]", "[data-rail-account]", "[data-sidebar-panel]"].map(
          (selector) => getComputedStyle(find(selector)).boxShadow,
        );
        const home = find("[data-rail-control=home] button");
        const logo = find("[data-rail-control=mode] button svg");
        const logoButton = logo.closest("button");
        const mark = logo.getBoundingClientRect();
        const frameTop =
          edge.getBoundingClientRect().top +
          parseFloat(getComputedStyle(edge, "::after").borderTopWidth);
        const centers = Array.from(
          root.querySelectorAll("[data-rail-control] button > svg, [data-rail-account]"),
          (el) => {
            const box = el.getBoundingClientRect();
            return (left ? box.left : innerWidth - box.right) + box.width / 2;
          },
        );
        const hit = (node) => {
          const b = node.getBoundingClientRect();
          return node.contains(
            document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2),
          );
        };
        const q = find("[data-sidebar-search]").getBoundingClientRect();
        const bar = find('[data-slot="status-bar-surface"]');
        const rail = find("[data-app-rail-frame]").getBoundingClientRect();
        const shellBox = shell.getBoundingClientRect();
        const pageBox = edge.getBoundingClientRect();
        const panelBottom = panel.getBoundingClientRect().bottom;
        const barBox = bar?.getBoundingClientRect();
        const barInsets = [];
        if (barBox) {
          const buttons = Array.from(bar.querySelectorAll("button"), (button) =>
            button.getBoundingClientRect(),
          );
          const settings = find("[data-rail-account] button").getBoundingClientRect();
          barInsets.push(buttons[0].left - barBox.left, barBox.right - buttons.at(-1).right);
          for (const button of buttons)
            barInsets.push(button.top - barBox.top, barBox.bottom - button.bottom);
          for (let i = 2; i < buttons.length; i++)
            barInsets.push(buttons[i].left - buttons[i - 1].right);
          if (railWidth) barInsets.push(barBox.bottom - settings.bottom, settings.top - barBox.top);
        }
        const coverage = document
          .elementFromPoint(q.left + q.width / 2, q.top + q.height / 2)
          ?.outerHTML?.slice(0, 145);
        return {
          hasStatus: Boolean(barBox),
          railGap: shellBox.bottom - rail.bottom,
          frameGap: shellBox.bottom - pageBox.bottom,
          topGap: parseFloat(getComputedStyle(edge).paddingTop),
          bottomEdgeInset: parseFloat(getComputedStyle(edge, "::after").bottom),
          statusBorderless:
            !bar ||
            (parseFloat(getComputedStyle(bar).borderTopWidth) === 0 &&
              getComputedStyle(bar, "::before").content === "none"),
          sidebarGap: pageBox.bottom - panelBottom,
          statusMatchesPage:
            !barBox ||
            (barBox.left === pageBox.left &&
              barBox.right === pageBox.right &&
              barBox.top === pageBox.bottom &&
              barBox.bottom === shellBox.bottom &&
              barBox.top === tab.getBoundingClientRect().bottom),
          barInsets,
          barClickable: !bar || railWidth === 0 || [...bar.querySelectorAll("button")].every(hit),
          samples,
          shadows,
          coverage,
          q: [q.left, q.right, q.top, q.bottom],
          initialWidth,
          centers,
          logoGap: logoButton.getBoundingClientRect().top - frameTop,
          logoSize: mark.width,
          logoButton: logoButton.getBoundingClientRect().width,
          homeButton: home.getBoundingClientRect().width,
          homeIcon: home.querySelector("svg").getBoundingClientRect().width,
          homeRadius: getComputedStyle(home).borderRadius,
          homeHit: railWidth === 0 || hit(home),
          searchHit:
            drawer.hasAttribute("data-collapsed") ||
            railWidth === 0 ||
            hit(find("[data-sidebar-search]")),
          handleHit:
            drawer.hasAttribute("data-collapsed") || hit(find('[aria-label="Resize sidebar"]')),
        };
      },
      { side, mode, railWidth, animate, reverse },
    );
    const context = JSON.stringify({ side, mode, railWidth, animate, reverse, values });
    assert.ok(values.topGap > 0, context);
    assert.equal(values.bottomEdgeInset, 0, context);
    assert.ok(values.statusBorderless, context);
    if (values.hasStatus) {
      assert.equal(values.railGap, 0, context);
      assert.ok(values.frameGap > 0, context);
    } else {
      assert.ok(Math.abs(values.railGap - values.topGap) < 0.25, context);
      assert.ok(Math.abs(values.frameGap - values.topGap) < 0.25, context);
    }
    assert.ok(Math.abs(values.sidebarGap) < 1, context);
    assert.ok(values.statusMatchesPage && values.barClickable, context);
    if (values.barInsets.length) {
      assert.equal(values.barInsets.length, railWidth ? 14 : 12, context);
      assert.ok(
        values.barInsets.every((inset) => Math.abs(inset - 6) < 0.1),
        context,
      );
    }
    assert.ok(
      values.samples.every((s) => s.rounded && s.mismatch < 0.1),
      context,
    );
    if (railWidth > 0) {
      assert.ok(Math.abs(values.logoButton - values.homeButton) < 0.2, context);
      assert.ok(Math.abs(values.homeIcon - 16) < 0.2, context);
      assert.equal(values.homeRadius, "6px", context);
      assert.ok(values.homeButton === 30 && values.homeButton - values.homeIcon === 14, context);
      assert.ok(values.centers.length >= 4, context);
      assert.ok(
        values.centers.every((x) => Math.abs(x - railWidth / 2) <= 0.25),
        context,
      );
      assert.ok(Math.abs(values.logoGap) <= 0.5 && Math.abs(values.logoSize - 16) <= 0.1, context);
    }
    assert.ok(values.homeHit && values.searchHit && values.handleHit, context);
    assert.deepEqual(values.shadows, ["none", "none", "none"], context);
    if (animate) {
      const widths = values.samples.map((s) => s.width);
      assert.ok(
        widths.some(
          (w) => w > railWidth + 1 && w < Math.max(values.initialWidth, widths.at(-1)) - 1,
        ),
        context,
      );
      assert.ok(
        values.samples.every((s) => s.width < railWidth + 1 || s.visible === "visible"),
        context,
      );
      if (reverse) {
        assert.ok(Math.abs(values.initialWidth - widths.at(-1)) < 1, context);
        assert.ok(
          widths.every((w, i) => !i || Math.abs(w - widths[i - 1]) < 150),
          context,
        );
      }
    }
  };
  const splits = async (width) => {
    await page.setViewportSize({ width, height: 780 });
    const geometry = await root.evaluate(async (root) => {
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const rect = (node) => {
        const { left, right, top, bottom, width, height } = node.getBoundingClientRect();
        return {
          left,
          right,
          top,
          bottom,
          width,
          height,
          radius: parseFloat(getComputedStyle(node).borderTopLeftRadius),
        };
      };
      const hub = root.querySelector("[data-workspace-pane]");
      const chat = root.querySelector("[data-misty-panel]");
      const edge = root.querySelector('[aria-label="Resize chat panel"]');
      const seam = edge.firstElementChild;
      const hits = [-4, 4].every((x) =>
        edge.contains(
          document.elementFromPoint(chat.getBoundingClientRect().left + x, innerHeight / 2),
        ),
      );
      return {
        hub: rect(hub),
        chat: rect(chat),
        seam: rect(seam),
        edge: rect(edge),
        hits,
        tiles: Array.from(hub.querySelectorAll("[data-hub-pane]"), rect),
      };
    });
    const {
      hub,
      chat,
      seam,
      edge,
      hits,
      tiles: [a, b],
    } = geometry;
    const context = JSON.stringify(geometry);
    assert.ok(
      [hub, chat, a, b].every((s) => s.radius === 0),
      context,
    );
    assert.ok(hub.right === chat.left && seam.left === chat.left && seam.width === 1, context);
    assert.ok(
      seam.top === chat.top && seam.bottom === chat.bottom && hits && edge.width >= 12,
      context,
    );
    if (hub.width < 768) assert.equal(b.top - a.bottom, 1, context);
    else assert.equal(b.left - a.right, 1, context);
  };
  await splits(1856);
  await splits(1320);
  for (const width of [480, 640, 1090]) {
    await page.setViewportSize({ width, height: 720 });
    const geometry = await root.evaluate(async (root) => {
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const chat = root.querySelector("[data-misty-panel]");
      const box = chat.getBoundingClientRect();
      const controls = Array.from(chat.querySelectorAll("[data-slot=framed-bar] button"), (el) => {
        const rect = el.getBoundingClientRect();
        return {
          left: rect.left,
          right: rect.right,
          hit: el.contains(
            document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2),
          ),
        };
      });
      return { left: box.left, right: box.right, width: box.width, controls };
    });
    const detail = JSON.stringify({ width, geometry });
    assert.ok(geometry.right <= width, detail);
    assert.equal(geometry.controls.length, 3, detail);
    for (const [index, button] of geometry.controls.entries()) {
      assert.ok(
        button.hit &&
          button.left >= (geometry.controls[index - 1]?.right ?? geometry.left) &&
          button.right <= geometry.right,
        detail,
      );
    }
    await root.getByRole("button", { name: "Open full chat" }).click();
    assert.equal(await page.locator("body").getAttribute("data-chat-action"), "open");
    await root.getByRole("button", { name: "Close chat" }).click();
    assert.equal(await page.locator("body").getAttribute("data-chat-action"), "close");
    // A saved 400 design pixels at the desktop's 4.4px spacing step.
    if (width === 1090) assert.equal(geometry.width, 440, detail);
  }
  await page.setViewportSize({ width: 1856, height: 780 });
  for (const side of ["left", "right"]) {
    if (side === "right") await action("Mirror");
    for (const mode of ["workbench", "terminal", "humans"]) {
      await stable(side, mode, 52);
      await action("Fold");
      await stable(side, mode, 52);
      await action("Fold");
    }
    await action("Rail only");
    await stable(side, "terminal", 52);
    await action("Status");
    await stable(side, "terminal", 52);
    await action("Status");
    await action("Rail only");
    await stable(side, "workbench", 52);
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await stable(side, "workbench", 52, true);
    const picker = root.getByRole("button", { name: "Switch Space" });
    await picker.click();
    await page.getByText("Space picker", { exact: true }).waitFor();
    const edgeX = side === "left" ? 53 : page.viewportSize().width - 53;
    const drawer = root.locator(".misty-sidebar-drawer");
    await page.mouse.move(edgeX, 105);
    assert.equal(await drawer.getAttribute("data-revealed"), null);
    await page.keyboard.press("Escape");
    await page.getByText("Space picker", { exact: true }).waitFor({ state: "hidden" });
    await page.mouse.move(edgeX, page.viewportSize().height - 8);
    assert.equal(await drawer.getAttribute("data-revealed"), null);
    await picker.evaluate((button) => button.blur());
    const hover = await root.evaluate(async (root, side) => {
      const drawer = root.querySelector(".misty-sidebar-drawer");
      const edge = root.querySelector("[data-shell-edge]");
      const panel = root.querySelector("[data-sidebar-panel]");
      const left = side === "left";
      const move = (x) =>
        window.dispatchEvent(new PointerEvent("pointermove", { clientX: x, clientY: 240 }));
      const samples = [];
      const watch = async (ms) => {
        const start = performance.now();
        while (performance.now() - start < ms) {
          await new Promise((r) => requestAnimationFrame(r));
          const mask = getComputedStyle(edge, "::after");
          const box = edge.getBoundingClientRect();
          const tab = panel.getBoundingClientRect();
          samples.push({
            rounded:
              (left ? box.left : innerWidth - box.right) === 52 &&
              parseFloat(left ? mask.borderTopLeftRadius : mask.borderTopRightRadius) >= 12,
            width: drawer.getBoundingClientRect().width,
            reveal: left ? tab.right : innerWidth - tab.left,
          });
        }
      };
      move(left ? 53 : innerWidth - 53);
      await watch(380);
      const shown = drawer.hasAttribute("data-revealed") && !panel.inert;
      move(innerWidth / 2);
      await watch(550);
      return { samples, shown, hidden: !drawer.hasAttribute("data-revealed") && panel.inert };
    }, side);
    assert.ok(hover.shown && hover.hidden, JSON.stringify(hover));
    assert.ok(
      hover.samples.every((s) => s.width === 52 && s.rounded),
      JSON.stringify(hover),
    );
    assert.ok(
      hover.samples.some((s) => s.reveal > 60 && s.reveal < 300),
      JSON.stringify(hover),
    );
    assert.equal(hover.samples.at(-1).reveal, 52);
    await stable(side, "workbench", 52, true);
    await stable(side, "workbench", 52, true, true);
    await action("Auto-hide");
    await stable(side, "workbench", 0, true);
    await stable(side, "workbench", 0, true);
    await action("Auto-hide");
    await page.emulateMedia({ reducedMotion: "reduce" });
  }
}
