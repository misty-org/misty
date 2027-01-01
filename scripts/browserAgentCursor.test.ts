import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { JSDOM } from "jsdom";

const read = (name: string) =>
  readFileSync(
    new URL(`../desktop/src-tauri/crates/page-runtime/js/browser/${name}.js`, import.meta.url),
    "utf8",
  );

test("cursor follows dispatched actions and does not intercept input", () => {
  const dom = new JSDOM("", {
    url: "https://example.test",
    runScripts: "outside-only",
  });
  try {
    const w = dom.window;
    w.eval(read("agent_cursor"));
    assert.equal(w.document.querySelector("misty-agent-cursor"), null);
    w[Symbol.for("misty.browser.agent.cursor")].move(120, 210);
    const cursor = w.document.querySelector("misty-agent-cursor") as HTMLElement;
    assert.equal(cursor.style.transform, "translate3d(118px,208px,0)");
    assert.equal(cursor.style.pointerEvents, "none");
    assert.equal(cursor.getAttribute("aria-hidden"), "true");
    w[Symbol.for("misty.browser.agent.cursor")].hide();
    assert.equal(cursor.style.opacity, "0");
  } finally {
    dom.window.close();
  }
});

test("cursor respects reduced motion and ignores invalid coordinates", () => {
  const dom = new JSDOM("", { url: "https://example.test", runScripts: "outside-only" });
  try {
    const w = dom.window;
    w.matchMedia = () => ({ matches: true }) as MediaQueryList;
    w.eval(read("agent_cursor"));
    const cursor = w[Symbol.for("misty.browser.agent.cursor")];
    cursor.move(NaN, 2);
    assert.equal(w.document.querySelector("misty-agent-cursor"), null);
    cursor.move(10, 10);
    cursor.move(100, 100);
    const host = w.document.querySelector("misty-agent-cursor") as HTMLElement;
    assert.equal(host.style.transition, "opacity 100ms");
    assert.equal(host.style.transform, "translate3d(98px,98px,0)");
    w.document.dispatchEvent(new w.Event("visibilitychange"));
    assert.equal(host.style.opacity, "0");
  } finally {
    dom.window.close();
  }
});
