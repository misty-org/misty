import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// Load each editor's own rules after the shell, as happens on first open.
function editorCSS(editor, path) {
  return readFileSync(new URL(path, import.meta.resolve(editor)), "utf8");
}
const css = [
  editorCSS("@misty/ui/canvas", "editor/styles/app.css"),
  editorCSS("@misty/ui/sheets", "styles/editor.css"),
  editorCSS("@misty/ui/sheets", "styles/ribbon.css"),
  editorCSS("@misty/ui/slides", "styles/ribbon.css"),
].join("\n");

function ribbon(prefix) {
  return `<div class="${prefix}-html ${prefix}-chrome-ribbon">
    <div class="${prefix}-ribbon">
      <button class="rb-btn rb-l">
        <svg class="rb-ico" width="24" height="24" data-control-glyph></svg>
        <svg class="rb-ico rb-caret" width="10" height="10" data-control-glyph></svg>
      </button>
    </div>
    <div class="${prefix}-ribbon rb-simplified">
      <button class="rb-btn rb-l">
        <svg class="rb-ico" width="24" height="24" data-control-glyph></svg>
      </button>
    </div>
    <button class="rb-btn"><svg class="rb-ico" width="16" height="16" data-control-glyph></svg></button>
    <svg class="rb-ico" width="40" height="40" data-fixed="40"></svg>
  </div>`;
}

export async function checkEditorDensity(browser, shellCSS) {
  const page = await browser.newPage({ reducedMotion: "reduce" });
  try {
    await page.route("**/*", (route) => route.abort());
    await page.setContent(`<!doctype html>${ribbon("oc")}${ribbon("op")}
      <div class="oc-root">
        <button>
          <svg class="lucide" width="15" height="15" data-control-glyph></svg>
          <svg class="lucide" width="18" height="18" data-control-glyph></svg>
        </button>
        <svg class="lucide" width="18" height="18" data-source-size="18"></svg>
        <svg width="18" height="18" data-fixed="18"></svg>
      </div>
      <div data-form-factor="touch">
        <div class="oc-root">
          <button><svg class="lucide" width="18" height="18" data-source-size="18"></svg></button>
        </div>
      </div>`);
    await page.addStyleTag({ content: shellCSS });
    await page.addStyleTag({ content: css });
    for (const base of [16, 20]) {
      await page.evaluate((size) => {
        document.documentElement.style.fontSize = size + "px";
      }, base);
      // Changing the root font may transition the root and then its descendants.
      await page.waitForFunction(
        (size) =>
          parseFloat(getComputedStyle(document.documentElement).fontSize) === size &&
          !document.getAnimations().some((animation) => animation instanceof CSSTransition),
        base,
        { timeout: 3000 },
      );
      const sizes = await page.evaluate((size) => {
        return Array.from(
          document.querySelectorAll("[data-control-glyph], [data-source-size], [data-fixed]"),
          (node) => {
            const { width, height } = node.getBoundingClientRect();
            const remSize =
              Number(node.dataset.sourceSize) || (node.classList.contains("rb-caret") ? 14 : 16);
            const expected = Number(node.dataset.fixed) || (remSize * size) / 16;
            return { width, height, expected, html: node.outerHTML };
          },
        );
      }, base);
      assert.equal(sizes.length, 15);
      for (const glyph of sizes) {
        assert.ok(
          [glyph.width, glyph.height].every((value) => Math.abs(value - glyph.expected) < 0.2),
          JSON.stringify({ base, glyph }),
        );
      }
    }
  } finally {
    await page.close();
  }
}
