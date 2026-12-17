// All image bytes are synthetic, entirely in memory. Assert against the
// terminal renderer's pixel buffers, without reading the system clipboard.
import assert from "node:assert/strict";

const apc = (body) => "\x1b_G" + body + "\x1b\\";
const upload = (f, w, h, data) => apc(`a=t,t=d,f=${f},s=${w},v=${h},i=10001,q=2,m=0;${data}`);
const draw = (crop = "") => "\x1b[2;2H" + apc("a=p,i=10001,p=30,c=1,r=1,z=0,C=1,q=2" + crop + ";");
const remove = apc("a=d,d=I,i=10001,q=2;");

// Read only the alpha distribution of a generated dollar sign from the
// fixture's xterm render pass. An opaque cell or a blank canvas would fail.
async function checkGlyphAlpha(page) {
  const result = await page.evaluate(async () => {
    const { term } = globalThis.tty;
    const screen = term.element.querySelector(".xterm-screen");
    const underlay = screen.querySelector("[data-herdr-underlay]");
    if (!underlay || globalThis.getComputedStyle(underlay).zIndex !== "-1") return false;
    if (globalThis.getComputedStyle(screen).isolation !== "isolate") return false;
    const row = screen.querySelector(".xterm-rows")?.children[1];
    if (row) {
      const glyph = [...row.children].find((cell) => cell.textContent.includes("$"));
      return !!glyph && globalThis.getComputedStyle(glyph).backgroundColor === "rgba(0, 0, 0, 0)";
    }
    const canvas = [...screen.querySelectorAll("canvas")].find(
      (el) => !el.className && el !== underlay && !el.hasAttribute("data-herdr-graphics"),
    );
    const gl = canvas?.getContext("webgl2");
    if (!gl) return false;
    const w = Math.floor(canvas.width / term.cols);
    const h = Math.floor(canvas.height / term.rows);
    return new Promise((done) => {
      const render = term.onRender(() => {
        render.dispose();
        const px = new Uint8Array(4 * w * h);
        gl.readPixels(w, canvas.height - 2 * h, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const alpha = px.filter((_, i) => i % 4 === 3);
        done(
          alpha.includes(0) && alpha.some((v) => v > 0 && v < 255) && alpha.some((v) => v > 127),
        );
      });
      term.refresh(0, term.rows - 1);
    });
  });
  assert.ok(result, "xterm paints the actual glyph with transparent edges above the image");
}

export async function checkHerdrGraphics(page, feed, takeInput) {
  const read = (behind = false) =>
    page.evaluate(async (behind) => {
      await new Promise((done) => globalThis.requestAnimationFrame(done));
      const { term } = globalThis.tty;
      const layer = term.element.querySelector(
        behind ? "[data-herdr-underlay]" : "[data-herdr-graphics]",
      );
      if (!layer) return null;
      const x = Math.floor((1.5 * layer.width) / term.cols);
      const y = Math.floor((1.5 * layer.height) / term.rows);
      return {
        color: [...layer.getContext("2d").getImageData(x, y, 1, 1).data],
        pointer: globalThis.getComputedStyle(layer).pointerEvents,
      };
    }, behind);
  const addonColor = () =>
    page.evaluate(() => {
      const image = globalThis.tty.images?.getImageAtBufferCell(0, 0);
      return [...image.getContext("2d").getImageData(0, 0, 1, 1).data];
    });
  const { png, size } = await page.evaluate(() => {
    const cv = globalThis.document.createElement("canvas");
    cv.width = cv.height = 2;
    const ctx = cv.getContext("2d");
    ctx.fillStyle = "#0000ff";
    ctx.fillRect(0, 0, 2, 2);
    const png = cv.toDataURL("image/png").split(",")[1];
    return { png, size: globalThis.atob(png).length };
  });
  // These native xterm image protocols remain independent.
  await feed(page, '\x1b[H\x1bPq"1;1;6;6#1;2;100;0;0#1!6~\x1b\\');
  assert.deepEqual(await addonColor(), [255, 0, 0, 255]);
  await feed(page, "\x1b[H\x1b]1337;File=inline=1;size=" + size + ":" + png + "\x07");
  assert.deepEqual(await addonColor(), [0, 0, 255, 255]);
  await feed(page, "\x1b[H\x1b[2J");

  const pane = page.locator('[role="tabpanel"]');
  await pane.evaluate((element) => (element.style.display = "none"));
  const pair = upload(24, 2, 1, "/wAAAP8A");
  for (const chunk of [pair.slice(0, 1), pair.slice(1, -1), pair.slice(-1), draw(",x=1,w=1,h=1")])
    await feed(page, chunk);
  assert.equal(await read(), null);
  await pane.evaluate((element) => element.style.removeProperty("display"));
  await page.waitForFunction(() => !!globalThis.document.querySelector("[data-herdr-graphics]"));
  assert.deepEqual(await read(), { color: [0, 255, 0, 255], pointer: "none" });
  await feed(page, apc("a=d,d=i,i=10001,p=30,q=2;"));
  assert.equal(await read(), null);
  await feed(page, draw(",w=1,h=1"));
  assert.deepEqual((await read()).color, [255, 0, 0, 255]);

  // Herdr retains negative z when placing a background image. Text can
  // arrive in the next native damage frame, with no repeated placement.
  const background = () => page.evaluate(() => globalThis.tty.term.options.theme.background);
  const initial = await background();
  const behind = draw(",w=1,h=1").replace("z=0", "z=-1");
  await feed(page, behind);
  assert.deepEqual((await read(true)).color, [255, 0, 0, 255]);
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  await feed(page, "\x1b[2;2H$");
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  assert.deepEqual((await read(true)).color, [255, 0, 0, 255]);
  await checkGlyphAlpha(page);
  await feed(page, "\x1b[2;2H ");
  assert.deepEqual((await read(true)).color, [255, 0, 0, 255]);
  // Also protect the second cell of a double-width glyph.
  await feed(page, "\x1b[2;1H界");
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  await feed(page, draw(",w=1,h=1").replace("p=30", "p=31").replace("w=1", "x=1,w=1"));
  assert.deepEqual((await read()).color, [0, 255, 0, 255]);
  await feed(page, apc("a=d,d=i,i=10001,p=31,q=2;"));
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  await feed(page, "\x1b[2;1H\x1b[2K");
  assert.deepEqual((await read(true)).color, [255, 0, 0, 255]);
  await feed(page, "\x1b[2;2H\x1b[44m \x1b[0m" + behind.replace("z=-1,", "z=-1073741825,"));
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  assert.deepEqual((await read(true)).color, [0, 0, 0, 0]);
  await feed(page, behind.replace("z=-1,", "z=-1073741824,"));
  assert.deepEqual((await read()).color, [255, 0, 0, 255]);
  await feed(page, "\x1b[2;2H\x1b[44m$\x1b[0m");
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  await feed(page, "\x1b[2;1H\x1b[2K");

  await feed(page, remove + upload(100, 2, 2, png) + draw());
  assert.equal(await read(true), null);
  assert.equal(await background(), initial);
  await page.waitForFunction(
    () => {
      const { term } = globalThis.tty;
      const layer = term.element.querySelector("[data-herdr-graphics]");
      return (
        layer
          ?.getContext("2d")
          .getImageData(
            Math.floor((1.5 * layer.width) / term.cols),
            Math.floor((1.5 * layer.height) / term.rows),
            1,
            1,
          ).data[2] === 255
      );
    },
    undefined,
    { timeout: 3000 },
  );
  await feed(page, remove + draw());
  assert.equal(await read(), null);

  await feed(page, apc("a=t,t=f,f=32,s=1,v=1,i=10001,q=2,m=0;YWJj") + draw());
  await feed(page, apc("a=q,t=d,i=1;\x1b[6n\x1b]52;c;dGVzdA==\x07\x1b[16t") + draw());
  assert.equal(await read(), null);
  assert.equal(await takeInput(page), "");
  await feed(page, upload(32, 1, 1, "/wAA/w==") + draw());
  assert.deepEqual((await read()).color, [255, 0, 0, 255]);
  await feed(page, remove + upload(32, 1, 1, "/wAAgA==") + behind);
  assert.deepEqual((await read(true)).color, [255, 0, 0, 128]);
  assert.deepEqual((await read()).color, [0, 0, 0, 0]);
  await page.evaluate(() => {
    const { term } = globalThis.tty;
    term.options.theme = { ...term.options.theme, background: "#192030" };
  });
  await page.waitForFunction(
    () => globalThis.tty.term.options.theme.background === "rgba(25,32,48,0)",
  );
  assert.deepEqual((await read(true)).color, [255, 0, 0, 128]);
  await feed(page, "\x1b[?1049l\x1b[?1049h" + draw());
  assert.equal(await read(), null);
  assert.equal(await read(true), null);
  assert.equal(await background(), "#192030");
  await page.evaluate((initial) => {
    const { term } = globalThis.tty;
    term.options.theme = { ...term.options.theme, background: initial };
  }, initial);

  const { cols, rows } = await page.evaluate(() => {
    const { term } = globalThis.tty;
    return { cols: term.cols, rows: term.rows };
  });
  const stack = Array.from(
    { length: 128 },
    (_, i) => "\x1b[1;1H" + apc(`a=p,i=10001,p=${i + 1},c=${cols},r=${rows},z=-1,C=1,q=2;`),
  );
  await feed(page, upload(32, 1, 1, "/wAA/w==") + stack.join(""));
  assert.deepEqual((await read(true)).color, [255, 0, 0, 255]);
  const pixels = await page
    .locator("[data-herdr-underlay]")
    .evaluate((layer) => layer.width * layer.height);
  assert.ok(pixels * stack.length <= 4 * 4_194_304);
  await feed(page, remove);
  assert.equal(await read(true), null);
}
