import assert from "node:assert/strict";
import { mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, type TestContext } from "node:test";
import { agentsBuilds } from "./agents_program.ts";
import { beforeBundle, workerDigest } from "./worker_bundle.ts";

const target = "x86_64-pc-windows-msvc";
const env = { TAURI_ENV_TARGET_TRIPLE: target };

function pair(t: TestContext) {
  const folder = mkdtempSync(join(tmpdir(), "misty-bundle-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const host = join(folder, "misty-agents-" + target + ".exe");
  const tui = join(folder, "misty-tui-" + target + ".exe");
  writeFileSync(host, "host");
  writeFileSync(tui, "terminal");
  return { folder, host, tui };
}

test("worker profiles match Tauri's short and long debug flags before the Cargo separator", () => {
  for (const action of ["build", "bundle"]) {
    const args = [action, "--target", target];
    assert.equal(agentsBuilds(args).release, true);
    for (const flag of ["-d", "--debug"]) {
      assert.equal(agentsBuilds([...args, flag]).release, false);
      assert.equal(agentsBuilds([...args, "--", flag]).release, true);
    }
  }
});

test("a build reuses its pair but rejects changed workers, mismatched profile and placeholders", (t) => {
  const { folder, host, tui } = pair(t);
  const checked = { ...env, MISTY_BUILD_WORKERS_SHA256: workerDigest(target, true, folder) };
  const verify = (options: NodeJS.ProcessEnv = checked) =>
    beforeBundle(options, folder, () => assert.fail("unexpected second compilation"));
  verify();
  assert.throws(() => verify({ ...checked, TAURI_ENV_DEBUG: "true" }), /changed/);
  for (const file of [tui, host]) {
    const original = file === tui ? "terminal" : "host";
    writeFileSync(file, original.toUpperCase());
    assert.throws(() => verify(), /changed/);
    writeFileSync(file, "");
    assert.throws(() => verify(), /Invalid desktop worker/);
    writeFileSync(file, original);
  }
  rmSync(tui);
  assert.throws(() => verify(), /ENOENT/);
  if (process.platform !== "win32") {
    symlinkSync(host, tui);
    assert.throws(() => verify(), /Invalid desktop worker/);
  }
});

test("a standalone bundle stages both workers before accepting the pair", (t) => {
  const { folder, tui } = pair(t);
  const builds: string[][] = [];
  const prepare = (args: string[]) => {
    builds.push(args);
    writeFileSync(tui, "built terminal");
    return agentsBuilds(args);
  };
  writeFileSync(tui, "");
  beforeBundle(env, folder, prepare);
  beforeBundle({ ...env, TAURI_ENV_DEBUG: "true" }, folder, prepare);
  for (const platform of ["ios", "android"])
    beforeBundle({ TAURI_ENV_PLATFORM: platform }, folder, prepare);
  assert.throws(() => beforeBundle({}, folder, prepare), /Missing Tauri/);
  assert.throws(
    () => beforeBundle({ TAURI_ENV_TARGET_TRIPLE: "../invalid" }, folder, prepare),
    /Unsupported/,
  );
  assert.deepEqual(builds, [
    ["build", "--target", target],
    ["build", "--target", target, "--debug"],
  ]);
});
