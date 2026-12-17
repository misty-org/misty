// Synthetic viewport only. No PTY, clipboard, IME or machine keyboard access.
import assert from "node:assert/strict";

export async function checkHerdrKeyboard(page, feed, takeInput) {
  const press = (key) => page.keyboard.press(key);
  await feed(page, "\x1b[>7u\x1b[?u\x1b[c");
  const reply = await takeInput(page);
  assert.ok(
    ["\x1b[?7u\x1b[?1;2c", "\x1b[?7u\x1b[?62;4;9;22c"].includes(reply),
    "answer flags before primary DA with or without the image addon",
  );
  await press("Control+b");
  assert.equal(await takeInput(page), "\x1b[98;5u\x1b[98;5:3u");
  await page.keyboard.down("b");
  await page.keyboard.down("b");
  assert.equal(await takeInput(page), "bb", "normal text and repeats remain literal");
  await page.keyboard.up("b");
  assert.equal(await takeInput(page), "\x1b[98;1:3u", "one key release");
  // Herdr client/shell/tests/input.rs::text_press_release_survives_shift_released_first_and_never_becomes_a_repeat.
  await page.keyboard.down("Shift");
  await page.keyboard.down("KeyA");
  await page.keyboard.up("Shift");
  await page.keyboard.up("KeyA");
  assert.equal(await takeInput(page), "A\x1b[97;1:3u");
  await press("Shift+Slash");
  assert.equal(await takeInput(page), "?\x1b[47:63;2:3u");
  await page.keyboard.insertText("b漢字");
  assert.equal(await takeInput(page), "b漢字", "committed text has no synthetic key-up");
  await page.keyboard.down("x");
  await page.evaluate(() => {
    const { textarea } = globalThis.tty.term;
    textarea.blur();
    textarea.focus();
  });
  await page.keyboard.up("x");
  assert.equal(await takeInput(page), "x", "no delayed printable release after blur");
  await page.keyboard.down("ArrowUp");
  await page.keyboard.down("ArrowUp");
  await page.keyboard.up("ArrowUp");
  assert.equal(await takeInput(page), "\x1b[1;1:1A\x1b[1;1:2A\x1b[1;1:3A");
  await feed(page, "\x1b[<1u\x1b[>31u");
  await press("Shift+KeyL");
  assert.equal(await takeInput(page), "\x1b[108:76;2:1;76u\x1b[108:76;2:3u");
  await press("Shift+Slash");
  assert.equal(await takeInput(page), "\x1b[47:63;2:1;63u\x1b[47:63;2:3u");
  await page.keyboard.insertText("漢字");
  assert.equal(await takeInput(page), "漢字");
  await page.keyboard.down("x");
  await page.evaluate(() => {
    const { textarea } = globalThis.tty.term;
    textarea.blur();
    textarea.focus();
  });
  await page.keyboard.up("x");
  assert.equal(await takeInput(page), "\x1b[120;1:1;120u", "no stale release after blur");
  await feed(page, "\x1b[<1u");
  await press("Control+b");
  assert.equal(await takeInput(page), "\x02", "restore legacy input");
}
