// macOS, from misty: node tasks/agents_program.ts dev --offline
// Then: node --test tests/desktop-geometry/herdr_pty.test.mjs
// Uses the downloaded Playwright engines, a synthetic private HOME, real
// sibling workers and Unix sockets only. No app, account or user project.
import assert from "node:assert/strict";
import { test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { chromium, webkit } from "@playwright/test";
import { buildHerdrFixture } from "./herdr_build.mjs";
import { buildBridge, launchBridge } from "./herdr_pty/bridge.mjs";

async function fit(page) {
  const dimensions = () =>
    page.evaluate(() => [globalThis.tty.term.cols, globalThis.tty.term.rows]);
  // Match the fixture's real grid without overriding xterm measurement.
  for (let n = 0; n < 8; n++) {
    await page.evaluate(
      () =>
        new Promise((done) =>
          globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(done)),
        ),
    );
    const [cols, rows] = await dimensions();
    if (cols === 110 && rows === 30) return;
    const { width, height } = page.viewportSize();
    await page.setViewportSize({
      width: width + Math.round((110 - cols) * 8.5),
      height: height + Math.round((30 - rows) * 16),
    });
  }
  assert.deepEqual(await dimensions(), [110, 30]);
}

async function exercise(page, { script, css }, bridge) {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route("**/*", (route) => route.abort());
  await page.exposeFunction("connectFixture", bridge.connect);
  await page.setContent('<!doctype html><div id="root"></div>');
  await page.addStyleTag({ content: css });
  await page.addScriptTag({ content: script });
  async function attached(n) {
    await page.waitForFunction(
      (count) =>
        globalThis.tty?.attached === count &&
        globalThis.tty.term?.textarea === globalThis.document.activeElement,
      n,
    );
    await fit(page);
    // Herdr sends DECSCUSR only when a cursor shape changes. Observe
    // each fresh xterm parser and let it process every directive normally.
    await page.evaluate(() => {
      const tty = globalThis.tty;
      tty.cursor = 0;
      tty.term.parser.registerCsiHandler({ intermediates: " ", final: "q" }, ([shape]) => {
        tty.cursor = shape;
        return false;
      });
    });
  }
  const cursor = () => page.evaluate(() => globalThis.tty.cursor);
  // Check xterm's actual keyboard output first. No arbitrary browser bytes
  // are sent into the PTY, only fixed key names mapped in bridge.rs.
  async function input(key, expected, command) {
    await page.evaluate(() => {
      globalThis.tty.inputs = [];
    });
    await page.keyboard.press(key);
    await page.waitForFunction(() => globalThis.tty.inputs.length > 0, undefined, {
      timeout: 2500,
    });
    assert.equal(await page.evaluate(() => globalThis.tty.inputs.join("")), expected, key);
    bridge.send(command);
  }
  // Check the terminal's own in-memory layer only. The native pane
  // uploads a static RGBA pixel, with no file or clipboard transport.
  const redPixel = () =>
    page.evaluate(async () => {
      await new Promise((done) => globalThis.requestAnimationFrame(done));
      const layer = globalThis.document.querySelector("[data-herdr-graphics]");
      if (!layer) return false;
      const pixels = layer.getContext("2d").getImageData(0, 0, layer.width, layer.height).data;
      for (let i = 0; i < pixels.length; i += 4)
        if (pixels[i] === 255 && !pixels[i + 1] && !pixels[i + 2] && pixels[i + 3] === 255)
          return true;
      return false;
    });
  async function screen(matches, reset = false, image = false) {
    let drawn = false;
    for (let i = 0; i < 24; i++) {
      await delay(120);
      const chunk = await bridge.read();
      if (!chunk.length) {
        if (drawn && image && (await redPixel())) return;
        continue;
      }
      const text = await page.evaluate(
        async ({ data, reset }) => {
          const { term, feed } = globalThis.tty;
          // Mirror the desktop's Utf8Stream across PTY reads. A tab's glyph
          // can straddle two writes, but replay starts a new stream.
          if (reset) globalThis.tty.decoder = new TextDecoder();
          feed(globalThis.tty.decoder.decode(Uint8Array.from(data), { stream: true }), reset);
          await new Promise((done) => term.write("", done));
          if (term.buffer.active.type !== "alternate") return "";
          return Array.from({ length: term.rows }, (_, i) =>
            term.buffer.active.getLine(i)?.translateToString(true),
          ).join("\n");
        },
        { data: [...chunk], reset },
      );
      reset = false;
      drawn = matches(text);
      if (drawn && (!image || (await redPixel()))) return;
    }
    throw Error(
      drawn && image ? "Missing Herdr inline RGBA pixel" : "Missing Herdr output: " + matches,
    );
  }

  const ready = (s) => s.includes("spaces") && s.includes("agents") && s.includes("fixture$");
  const prefix = () => input("Control+b", "\x1b[98;5u\x1b[98;5:3u", "prefix");
  await attached(1);
  await screen(ready, true);
  await prefix();
  await input("Shift+Slash", "?\x1b[47:63;2:3u", "help");
  await screen((s) => s.includes("keybinds"));
  await input("Escape", "\x1b[27;1u\x1b[27;1:3u", "escape");
  await screen((s) => ready(s) && !s.includes("keybinds"));
  await prefix();
  await input("c", "c\x1b[99;1:3u", "new");
  await screen((s) => s.includes("new tab"));
  await input("Enter", "\r", "enter");
  await screen(
    (s) => ready(s) && s.includes("enhanced") && s.split("\n")[0].includes("2"),
    false,
    true,
  );
  // The synthetic pane requests enhanced keyboard input and prints what
  // arrives after Herdr has parsed and re-encoded it, like an editor would.
  // A confirmed keyboard distinguishes an ASCII text commit from a
  // physical key under REPORT_ALL even when the first frame was delayed.
  await page.evaluate(() => {
    globalThis.tty.inputs = [];
  });
  await page.keyboard.insertText("z");
  assert.equal(await page.evaluate(() => globalThis.tty.inputs.join("")), "z");
  bridge.send("commit-text");
  await screen((s) => s.includes("fixture$ enhanced z"));
  await input("Control+Tab", "\x1b[9;5u\x1b[9;5:3u", "ctrl-tab");
  await screen((s) => s.includes("^[[9;5u"));
  await input("Control+Backspace", "\x1b[127;5u\x1b[127;5:3u", "ctrl-erase");
  const second = (s) => s.includes("^[[9;5u^[[9;5:3u^[[127;5u^[[127;5:3u");
  await screen(second);
  assert.equal(await cursor(), 4, "native steady underline");
  await page.getByRole("button", { name: "Herdr sessions" }).click();
  await page.getByRole("menuitem", { name: "Detach Herdr" }).click();
  await page.waitForFunction(() => globalThis.tty.detached === 1);
  await page.evaluate(() => {
    globalThis.tty.inputs = [];
  });
  await page.getByRole("button", { name: "Reattach" }).click();
  await attached(2);
  await screen(second, true);
  assert.equal(await cursor(), 4, "snapshot restores the same steady underline");
  // A fresh xterm starts with an ANSI snapshot and no cached image. Relay
  // just the existing, owner-authorized appearance reply to the native client.
  assert.equal(await redPixel(), false, "No image history in the viewer snapshot");
  const dark = "\x1b[?997;1n";
  const light = "\x1b[?997;2n";
  await page.waitForFunction(
    (expected) => globalThis.tty.inputs.some((input) => expected.includes(input)),
    [dark, light],
  );
  const response = await page.evaluate(
    (expected) => globalThis.tty.inputs.find((input) => expected.includes(input)),
    [dark, light],
  );
  assert.ok(response === dark || response === light);
  bridge.send(response === dark ? "dark-theme" : "light-theme");
  await screen(second, false, true);
  await prefix();
  // The enhanced tab keeps report-all active after the viewer reattaches.
  await input("1", "\x1b[49;1:1;49u\x1b[49;1:3u", "first");
  await screen(
    (s) => ready(s) && s.includes("legacy") && s.split("\n")[0].includes("2") && !second(s),
  );
  // The very same keys must retain the familiar Tab and ^H bytes in a
  // legacy child. This also proves the first tab is still interactive.
  await input("Control+Tab", "\x1b[9;5u\x1b[9;5:3u", "ctrl-tab");
  await screen((s) => s.includes("legacy ^I"));
  await input("Control+Backspace", "\x1b[127;5u\x1b[127;5:3u", "ctrl-erase");
  await screen((s) => s.includes("legacy ^I^H"));
  assert.equal(await cursor(), 0, "legacy tab returns to the default cursor");
  assert.deepEqual(errors, []);
}

test(
  "Misty Herdr keyboard, native tab state and PTY reattachment",
  { skip: process.platform !== "darwin", timeout: 210000 },
  async (t) => {
    const binary = buildBridge(t);
    const fixture = await buildHerdrFixture({ pty: true });
    for (const engine of [webkit, chromium]) {
      await t.test(engine.name(), async () => {
        const browser = await engine.launch({ headless: true });
        const bridge = launchBridge(binary);
        try {
          const page = await browser.newPage({
            viewport: { width: engine === webkit ? 994 : 969, height: 560 },
            deviceScaleFactor: 2,
            offline: true,
          });
          page.setDefaultTimeout(12000);
          await exercise(page, fixture, bridge);
        } finally {
          await Promise.all([bridge.stop(), browser.close()]);
        }
      });
    }
  },
);
