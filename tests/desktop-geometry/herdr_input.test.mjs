// Real Herdr viewer and xterm. Only simulate PTY output and inspect the bytes
// sent to its in-memory input sink. No native host, shell or clipboard.
import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium, webkit } from "@playwright/test";
import { buildHerdrFixture } from "./herdr_build.mjs";
import { checkHerdrKeyboard } from "./herdr_pty/keyboard.mjs";
import { checkHerdrGraphics } from "./herdr_pty/graphics.mjs";

const { css, script } = await buildHerdrFixture({ pty: true });

async function feed(page, data) {
  await page.evaluate(async (data) => {
    const { term, feed } = globalThis.tty;
    feed(data, false);
    await new Promise((done) => term.write("", done));
  }, data);
}

const takeInput = (page) => page.evaluate(() => globalThis.tty.inputs.splice(0).join(""));

async function wheel(page, direction, options = {}) {
  // Target the same cell on both engines, independent of device pixel ratio.
  await page.evaluate(
    ({ deltaY, options }) => {
      const { WheelEvent } = globalThis;
      const { term } = globalThis.tty;
      const screen = term.element.querySelector(".xterm-screen");
      const { left, top, width, height } = screen.getBoundingClientRect();
      screen.dispatchEvent(
        new WheelEvent("wheel", {
          clientX: left + (width * 9.5) / term.cols,
          clientY: top + (height * 4.5) / term.rows,
          bubbles: true,
          cancelable: true,
          deltaMode: WheelEvent.DOM_DELTA_LINE,
          deltaY,
          ...options,
        }),
      );
    },
    { deltaY: direction, options },
  );
  return takeInput(page);
}

for (const engine of [webkit, chromium]) {
  test(engine.name() + " Herdr terminal input", async (t) => {
    const browser = await engine.launch();
    t.after(() => browser.close());
    const errors = [];
    const page = await browser.newPage({ offline: true });
    page.on("pageerror", (error) => errors.push(error.message));
    await page.route("**/*", (route) => route.abort());
    await page.exposeFunction("connectFixture", (open) => assert.equal(open, true));
    await page.setContent('<!doctype html><div id="root" data-split></div>');
    await page.addStyleTag({ content: css });
    await page.addScriptTag({ content: script });
    await page.waitForFunction(
      () =>
        globalThis.tty?.attached === 1 &&
        globalThis.tty.term?.textarea === globalThis.document.activeElement,
    );
    await feed(page, "\x1b[?1049h");

    await t.test("the first Herdr frame fits beside chat before any resize", async () => {
      const first = await page.evaluate(() => {
        const { term, attachGrid, resizeGrid } = globalThis.tty;
        return {
          launched: JSON.parse(globalThis.document.body.dataset.launchGrid),
          attached: attachGrid,
          resized: resizeGrid,
          visible: { cols: term.cols, rows: term.rows },
          terminals: globalThis.document.querySelectorAll(".xterm").length,
        };
      });
      assert.equal(first.terminals, 1);
      const { cols, rows, pixels } = first.launched;
      assert.deepEqual({ cols, rows }, first.visible);
      assert.deepEqual(first.attached, first.visible);
      assert.deepEqual(first.resized, first.launched);
      // Herdr reads total pixels through ioctl. Its integer cell size must
      // agree with xterm's live CSI 16 t reply at the first attached grid.
      assert.ok(pixels.width >= cols && pixels.height >= rows);
      await feed(page, "\x1b[16t");
      await page.waitForFunction(() => globalThis.tty.inputs.length > 0);
      assert.equal(await takeInput(page), `\x1b[6;${pixels.height / rows};${pixels.width / cols}t`);
      await feed(page, `\x1b[H spaces\x1b[1;27H1     +\x1b[2;27H~ %\x1b[${rows};${cols}H#`);
      const edges = await page.evaluate(() => {
        const { term } = globalThis.tty;
        const line = (i) => term.buffer.active.getLine(i).translateToString(true);
        const screen = term.element.querySelector(".xterm-screen").getBoundingClientRect();
        const pane = globalThis.document.querySelector('[role="tabpanel"]').getBoundingClientRect();
        const chat = globalThis.document.querySelector("[data-chat-pane]").getBoundingClientRect();
        return {
          header: line(0),
          prompt: line(1),
          marker: line(term.rows - 1),
          insets: [
            screen.top - pane.top,
            screen.left - pane.left,
            chat.left - screen.right,
            pane.bottom - screen.bottom,
          ],
        };
      });
      assert.match(edges.header, /^ spaces +1 +\+$/);
      assert.match(edges.prompt, /^ +~ %$/);
      assert.equal(edges.marker.indexOf("#"), cols - 1);
      assert.ok(
        edges.insets.every((gap) => gap >= 5),
        JSON.stringify(edges.insets),
      );
      await page.locator("[data-chat-pane]").evaluate((node) => node.remove());
      await page.waitForFunction(
        (cols) => {
          const { term, resizeGrid } = globalThis.tty;
          return (
            term.cols > cols && resizeGrid?.cols === term.cols && resizeGrid.rows === term.rows
          );
        },
        cols,
        { timeout: 3500 },
      );
      assert.equal(await page.locator("body").getAttribute("data-launches"), "1");
      await feed(page, "\x1b[2J\x1b[H");
    });

    await t.test("inline images are local, bounded and cannot inject input", () =>
      checkHerdrGraphics(page, feed, takeInput),
    );
    await t.test("a wheel never recalls shell history while mouse capture is off", async () => {
      assert.equal(await wheel(page, -1), "");
      assert.equal(await wheel(page, 1), "");
    });
    await t.test("trackpad horizontal motion reaches only captured Herdr SGR panes", async () => {
      assert.equal(await wheel(page, 0, { deltaX: 1 }), "");
      await feed(page, "\x1b[?1003h\x1b[?1006h");
      assert.equal(await wheel(page, 0, { deltaX: -1 }), "\x1b[<66;10;5M");
      assert.equal(await wheel(page, 0, { deltaX: 1 }), "\x1b[<67;10;5M");
      assert.equal(await wheel(page, 0, { deltaX: 1, altKey: true }), "\x1b[<75;10;5M");
      assert.equal(await wheel(page, 0, { deltaX: 1, ctrlKey: true }), "");
      assert.equal(await wheel(page, 1, { deltaX: 0.1 }), "\x1b[<65;10;5M");
      const step = await page.evaluate(() => {
        const { term } = globalThis.tty;
        return (
          term.element.querySelector(".xterm-screen").getBoundingClientRect().width / term.cols
        );
      });
      const small = { deltaX: step * 0.6, deltaMode: 0 };
      assert.equal(await wheel(page, 0, small), "");
      assert.equal(await wheel(page, 0, small), "\x1b[<67;10;5M");
      await feed(page, "\x1b[?1016h");
      assert.equal(await wheel(page, 0, { deltaX: 1, clientX: 0, clientY: 0 }), "");
      const [x, y] = await page.evaluate(() => {
        const { term } = globalThis.tty;
        const { left, top } = term.element.querySelector(".xterm-screen").getBoundingClientRect();
        return [Math.ceil(left), Math.ceil(top)];
      });
      assert.equal(await wheel(page, 0, { deltaX: 1, clientX: x, clientY: y }), "\x1b[<67;1;1M");
      assert.equal(await wheel(page, -1, { clientX: x, clientY: y }), "\x1b[<64;1;1M");
      await feed(page, "\x1b[?1016l");
      assert.equal(await wheel(page, 0, { deltaX: 1 }), "");
      await feed(page, "\x1b[?1003l");
    });
    await t.test("Herdr receives SGR mouse reports until it releases capture", async () => {
      await feed(page, "\x1b[?1003h\x1b[?1006h");
      assert.equal(await wheel(page, -1), "\x1b[<64;10;5M");
      assert.equal(await wheel(page, 1), "\x1b[<65;10;5M");
      // Reproduce a two-cell native selection without touching the clipboard.
      await page.evaluate(() => {
        const { term } = globalThis.tty;
        const screen = term.element.querySelector(".xterm-screen");
        const { left, top, width, height } = screen.getBoundingClientRect();
        for (const [type, col, buttons] of [
          ["mousedown", 9, 1],
          ["mousemove", 10, 1],
          ["mouseup", 10, 0],
        ]) {
          screen.dispatchEvent(
            new globalThis.MouseEvent(type, {
              clientX: left + (width * (col + 0.5)) / term.cols,
              clientY: top + (height * 4.5) / term.rows,
              bubbles: true,
              cancelable: true,
              buttons,
            }),
          );
        }
      });
      assert.equal(await takeInput(page), "\x1b[<0;10;5M\x1b[<32;11;5M\x1b[<0;11;5m");
      await feed(page, "\x1b[?1006l\x1b[?1003l");
      assert.equal(await wheel(page, -1), "");
    });
    await t.test("SGR pixel positions use Herdr's one-based rounded PTY grid", async () => {
      await feed(page, "\x1b[?1003h\x1b[?1016h");
      const expected = await page.evaluate(() => {
        const { term } = globalThis.tty;
        const screen = term.element.querySelector(".xterm-screen");
        const { left, top, width, height } = screen.getBoundingClientRect();
        const cols = Math.round(screen.clientWidth / term.cols) * term.cols;
        const rows = Math.round(screen.clientHeight / term.rows) * term.rows;
        const x = Math.ceil(left);
        const y = Math.ceil(top);
        const lastX = Math.floor(left + width - 1);
        const lastY = Math.floor(top + height - 1);
        const output = [];
        for (const [type, clientX, clientY, buttons, key] of [
          ["mousedown", x, y, 1, 0],
          ["mousemove", lastX, lastY, 1, 32],
          ["mouseup", lastX, lastY, 0, 0],
        ]) {
          screen.dispatchEvent(
            new globalThis.MouseEvent(type, {
              clientX,
              clientY,
              buttons,
              bubbles: true,
              cancelable: true,
            }),
          );
          output.push(
            "\x1b[<" +
              key +
              ";" +
              (1 + Math.floor(((clientX - left) / width) * cols)) +
              ";" +
              (1 + Math.floor(((clientY - top) / height) * rows)) +
              (buttons ? "M" : "m"),
          );
        }
        return output.join("");
      });
      assert.equal(await takeInput(page), expected);
      // The identical numeric text outside pointer dispatch must pass unchanged.
      const literal = "\x1b[<0;0;0M";
      await page.evaluate((text) => globalThis.tty.term.paste(text), literal);
      assert.equal(await takeInput(page), literal);
      await feed(page, "\x1b[?1016l\x1b[?1003l");
    });
    await t.test(
      "a Unicode multiline paste reaches Herdr in a single bracketed payload",
      async () => {
        await feed(page, "\x1b[?2004h");
        // A synthetic event supplies its own text. The system clipboard is never read.
        await page.evaluate(() => {
          const paste = new globalThis.Event("paste", { bubbles: true, cancelable: true });
          Object.defineProperty(paste, "clipboardData", {
            value: { getData: (type) => (type === "text/plain" ? "one\n二\r\nthree" : "") },
          });
          globalThis.tty.term.textarea.dispatchEvent(paste);
        });
        assert.equal(await takeInput(page), "\x1b[200~one\r二\rthree\x1b[201~");
        await feed(page, "\x1b[?2004l");
      },
    );
    await t.test("Herdr receives modified letters and non-Latin base key reports", async () => {
      await page.keyboard.press("Control+Shift+a");
      assert.equal(await takeInput(page), "\x1b[97;6u");
      await page.evaluate(() => {
        globalThis.tty.term.textarea.dispatchEvent(
          new globalThis.KeyboardEvent("keydown", {
            bubbles: true,
            cancelable: true,
            ctrlKey: true,
            code: "KeyB",
            key: "и",
          }),
        );
      });
      assert.equal(await takeInput(page), "\x1b[1080::98;5u");
    });
    await t.test("paging and editor keys retain their modifiers", async () => {
      for (const [key, bytes] of [
        ["PageUp", "\x1b[5~"],
        ["PageDown", "\x1b[6~"],
        ["Shift+PageUp", "\x1b[5;2~"],
        ["Shift+PageDown", "\x1b[6;2~"],
        ["Control+Shift+PageDown", "\x1b[6;6~"],
        ["Alt+PageUp", "\x1b[5;3~"],
        ["Control+Slash", "\x1b[47;5u"],
        ["Shift+Tab", "\x1b[Z"],
        ["Control+Tab", "\x1b[9;5u"],
        ["Control+Backspace", "\x1b[127;5u"],
        ["Shift+Enter", "\x1b[13;2u"],
        ["Control+b", "\x02"],
      ]) {
        await page.keyboard.press(key);
        assert.equal(await takeInput(page), bytes, key);
      }
    });
    await t.test(
      "Herdr negotiates enhanced key presses, repeats and releases locally",
      async () => {
        await checkHerdrKeyboard(page, feed, takeInput);
      },
    );
    await t.test("Herdr images remain behind text after fallback to xterm DOM", async () => {
      await page.evaluate(() => globalThis.tty.webgl?.dispose());
      await page.waitForFunction(() => !!globalThis.tty.term.element.querySelector(".xterm-rows"));
      await checkHerdrGraphics(page, feed, takeInput);
    });
    assert.deepEqual(errors, []);
  });
}

for (const engine of [webkit, chromium]) {
  test(
    engine.name() + " Herdr switches Spaces and restores input after hidden resizes",
    async (t) => {
      const browser = await engine.launch();
      t.after(() => browser.close());
      const page = await browser.newPage({
        offline: true,
        viewport: { width: 1060, height: 650 },
        deviceScaleFactor: 2,
      });
      const errors = [];
      page.on("pageerror", (error) => errors.push(error.message));
      await page.route("**/*", (route) => route.abort());
      await page.exposeFunction("connectFixture", () => {});
      await page.setContent(
        '<!doctype html><div id="root" style="display:none"></div><input aria-label="Other pane">',
      );
      await page.addStyleTag({ content: css });
      await page.addScriptTag({ content: script });
      page.setDefaultTimeout(4000);
      const attached = async (n, focused = true) => {
        await page.waitForFunction(
          ({ n, focused }) => {
            const tty = globalThis.tty;
            return (
              tty?.attached === n &&
              tty.detached === n - 1 &&
              tty.term?.textarea &&
              (!focused || tty.term.textarea === globalThis.document.activeElement)
            );
          },
          { n, focused },
        );
        assert.equal(await page.locator(".xterm").count(), 1);
        return page.evaluate(() => globalThis.tty.current);
      };
      const switchTo = (space) =>
        page.locator("#root").evaluate((el, next) => (el.dataset.space = next), space);
      const resize = async (width, height) => {
        const previous = await page.evaluate(() => [
          globalThis.tty.term.cols,
          globalThis.tty.term.rows,
        ]);
        await page.setViewportSize({ width, height });
        await page.waitForFunction(([cols, rows]) => {
          const { term, resizeGrid } = globalThis.tty;
          const last = globalThis.tty.events.filter((event) => event.event === "resize").at(-1);
          return (
            last?.id === globalThis.tty.current &&
            (term.cols !== cols || term.rows !== rows) &&
            term.cols === resizeGrid.cols &&
            term.rows === resizeGrid.rows &&
            term.cols > 2 &&
            term.rows > 1
          );
        }, previous);
        const { pixels, measured } = await page.evaluate(() => {
          const { term, resizeGrid } = globalThis.tty;
          const screen = term.element.querySelector(".xterm-screen");
          return {
            pixels: resizeGrid.pixels,
            measured: {
              width: Math.round(screen.clientWidth / term.cols) * term.cols,
              height: Math.round(screen.clientHeight / term.rows) * term.rows,
            },
          };
        });
        assert.deepEqual(pixels, measured);
      };
      // Mount behind a collapsed layout before the first WebKit frame.
      // The client must not open at a guessed 100x30 or xterm's minimum.
      await page.waitForFunction(() => globalThis.document.querySelector("[data-herdr-stage]"));
      await page.evaluate(
        () =>
          new Promise((done) =>
            globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(done)),
          ),
      );
      assert.equal(await page.locator("body").getAttribute("data-launches"), null);
      await page.locator("#root").evaluate((node) => node.style.removeProperty("display"));
      const first = await attached(1);
      const startup = await page.evaluate(() => {
        const { cols, rows } = JSON.parse(globalThis.document.body.dataset.launchGrid);
        return { measured: { cols, rows }, attached: globalThis.tty.attachGrid };
      });
      assert.deepEqual(startup.attached, startup.measured);
      assert.equal(await page.locator("body").getAttribute("data-launches"), "1");
      await feed(page, "\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[HSpace A");
      await page.keyboard.press("Control+b");
      await page.locator('[role="tabpanel"]').evaluate((node) => (node.inert = true));
      await page.waitForFunction(() => globalThis.tty.term.options.disableStdin);
      const initial = await page.evaluate(() => globalThis.tty.events.length);
      await page.setViewportSize({ width: 730, height: 460 });
      await page.keyboard.press("x");
      await wheel(page, 0, { deltaX: 1 });
      await page.evaluate(
        () =>
          new Promise((done) =>
            globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(done)),
          ),
      );
      assert.equal(await page.evaluate(() => globalThis.tty.events.length), initial);
      await page.locator('[role="tabpanel"]').evaluate((node) => (node.inert = false));
      await page.waitForFunction(
        () =>
          globalThis.tty.term.textarea === globalThis.document.activeElement &&
          !globalThis.tty.term.options.disableStdin,
      );
      await resize(810, 525);
      await switchTo("other");
      const other = await attached(2);
      assert.notEqual(first, other);
      await feed(page, "\x1b[?1049h\x1b[HSpace B");
      const frame = await page.evaluate(async (id) => {
        const { term, feed } = globalThis.tty;
        feed("late frame from A", true, id);
        await new Promise((done) => term.write("", done));
        return term.buffer.active.getLine(0).translateToString(true);
      }, first);
      assert.equal(frame, "Space B");
      await resize(1000, 610);
      await page.keyboard.press("b");
      await page.waitForFunction(() =>
        globalThis.tty.events.some((event) => event.event === "input" && event.bytes === "b"),
      );
      await page.getByLabel("Other pane").focus();
      await switchTo("space");
      assert.equal(await attached(3, false), first);
      await resize(1090, 640);
      assert.equal(
        await page.evaluate(() => globalThis.document.activeElement.getAttribute("aria-label")),
        "Other pane",
      );
      await page.locator(".xterm-screen").click();
      await page.keyboard.press("a");
      await page.waitForFunction(() =>
        globalThis.tty.events.some((event) => event.event === "input" && event.bytes === "a"),
      );
      const events = await page.evaluate(() => globalThis.tty.events);
      assert.deepEqual(
        events.filter((e) => e.event === "input").map((e) => [e.id, e.bytes]),
        [
          [first, "\x02"],
          [other, "b"],
          [first, "a"],
        ],
      );
      assert.deepEqual(
        events.filter((e) => e.event === "detach").map((e) => e.id),
        [first, other],
      );
      assert.equal(await page.locator("body").getAttribute("data-launches"), "1");
      assert.deepEqual(errors, []);
    },
  );
}
