import { test } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { withoutAppleSiliconHelpers } from "./intel_mac.ts";

const config = join(import.meta.dirname, "../src-tauri/tauri.conf.json");

test("an Intel Mac build leaves out the helpers that only run on Apple silicon", () => {
  const args = withoutAppleSiliconHelpers(
    ["build", "--bundles", "app,dmg", "--target", "x86_64-apple-darwin"],
    config,
  );
  const merged = JSON.parse(args[args.length - 1]) as { bundle: { externalBin: string[] } };
  assert.equal(args[args.length - 2], "--config");
  assert.ok(merged.bundle.externalBin.includes("target/workers/misty-agent-shell"));
  assert.ok(!merged.bundle.externalBin.includes("target/workers/misty-models"));
});

test("every other build keeps its helpers", () => {
  for (const args of [
    ["build", "--target", "aarch64-apple-darwin"],
    ["build"],
    ["dev", "--target", "x86_64-apple-darwin"],
  ]) {
    assert.deepEqual(withoutAppleSiliconHelpers(args, config), args);
  }
});
