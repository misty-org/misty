import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { prepareDevelopmentCopy } from "./run_windows_desktop.ts";

test("Windows dev copies stay next to both sidecars and leave earlier runs intact", (t) => {
  const directory = mkdtempSync(join(tmpdir(), "misty-win-test-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const binary = join(directory, "misty-desktop.exe");
  const sidecars = ["misty-agents.exe", "misty-tui.exe"];
  for (const name of sidecars) writeFileSync(join(directory, name), name);
  writeFileSync(binary, "first");
  const first = prepareDevelopmentCopy(binary);
  writeFileSync(binary, "second");
  const second = prepareDevelopmentCopy(binary);
  assert.notEqual(binary, first);
  assert.notEqual(first, second);
  assert.equal(readFileSync(first, "utf8"), "first");
  assert.equal(readFileSync(second, "utf8"), "second");
  for (const copy of [first, second]) {
    assert.equal(dirname(copy), directory);
    for (const name of sidecars)
      assert.equal(readFileSync(join(dirname(copy), name), "utf8"), name);
  }
});
