import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import test from "node:test";
import { renderTerminalPalette, paletteFile } from "./terminal_theme.ts";

test("Misty Terminal follows every light and dark role in @misty/ui", () => {
  assert.equal(
    readFileSync(paletteFile, "utf8"),
    renderTerminalPalette(),
    "Run node tasks/terminal_theme.ts after editing the Misty theme",
  );
});
test("missing tones cannot silently fall back to a different product's palette", () => {
  assert.throws(() => renderTerminalPalette(":root { }"), /Missing dark color/);
});
