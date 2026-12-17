import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { auditWorkers, checkWorkerSources, workerInventory } from "./worker_sources.ts";

const repo = fileURLToPath(new URL("../", import.meta.url));
test(
  "a clean worker export resolves both Cargo targets and catches omitted embedded files",
  { skip: !existsSync(join(repo, ".git")) },
  (t) => {
    const tmp = mkdtempSync(join(tmpdir(), "misty-worker-test-"));
    t.after(() => rmSync(tmp, { recursive: true, force: true }));
    const root = join(tmp, "source");
    const exported = auditWorkers("--worktree", repo, root);
    assert.ok(!existsSync(join(root, ".git")));
    for (const path of ["src-tauri/target", "packages/terminal-tui/target", "node_modules"])
      assert.ok(!existsSync(join(root, path)));
    const result = checkWorkerSources(root);
    assert.ok(result.embeddedFonts >= 82);
    assert.equal(exported.sourceSha256, result.sourceSha256);
    assert.ok(result.sourceFiles > result.files);
    assert.match(result.sourceSha256, /^[a-f0-9]{64}$/);
    const protectedPath = join(tmp, "existing");
    mkdirSync(protectedPath);
    writeFileSync(join(protectedPath, "local.txt"), "keep");
    assert.throws(() => auditWorkers("--worktree", repo, protectedPath), /EEXIST/);
    assert.equal(readFileSync(join(protectedPath, "local.txt"), "utf8"), "keep");
    assert.ok(!existsSync(join(protectedPath, "src-tauri")));
    const app = join(root, "package.json");
    const initial = readFileSync(app);
    writeFileSync(app, Buffer.concat([initial, Buffer.from("\n")]));
    const changed = checkWorkerSources(root);
    assert.equal(changed.sha256, result.sha256);
    assert.notEqual(changed.sourceSha256, result.sourceSha256);
    writeFileSync(app, initial);
    assert.ok(result.terminal > 0 && result.includes > 0 && result.modules > 0);
    assert.match(result.herdr, /^[0-9a-f]{40}$/);
    function remove(path: string, reason: RegExp) {
      const file = join(root, path);
      const bytes = readFileSync(file);
      rmSync(file);
      assert.throws(() => checkWorkerSources(root), reason);
      writeFileSync(file, bytes);
    }
    remove("src-tauri/crates/host/terminals.rs", /requires module terminals/);
    remove("NOTICE", /Missing release sources/);
    remove("tasks/desktop_licenses.ts", /Missing release sources/);
    remove("packages/sdk/LICENSE", /Missing desktop source notice/);
    const license = join(root, "packages/terminal-tui/LICENSE");
    const notice = readFileSync(license);
    writeFileSync(license, "\n");
    assert.throws(() => checkWorkerSources(root), /Missing desktop source notice/);
    writeFileSync(license, notice);
    remove("packages/docs/LICENSE", /Missing desktop source notice/);
    remove("packages/canvas/crates/oc-model/fonts/OFL-Geist.txt", /Missing desktop source notice/);
    remove("packages/docs/crates/casual-doc-layout/fonts/Roboto-Regular.ttf", /requires .*Roboto/);
    remove(
      "packages/slides/crates/casual-slide-text/fonts/noto/NotoNaskhArabic-Bold.ttf",
      /requires .*NotoNaskhArabic/,
    );
    remove("tasks/worker_bundle.ts", /Missing release sources/);
    for (const platform of ["macos", "windows"]) {
      const config = join(root, "src-tauri/tauri." + platform + ".conf.json");
      const saved = readFileSync(config);
      writeFileSync(config, JSON.stringify({ build: { beforeBundleCommand: null } }));
      assert.throws(() => checkWorkerSources(root), /Missing desktop worker preflight/);
      writeFileSync(
        config,
        JSON.stringify({ bundle: { externalBin: ["target/workers/misty-agents"] } }),
      );
      assert.throws(() => checkWorkerSources(root), /Missing Tauri externalBin misty-tui/);
      writeFileSync(config, saved);
    }
    remove("src-tauri/crates/agents/tests/terminal_recovery.rs", /Missing release sources/);
    remove("packages/terminal-tui/Cargo.lock", /Missing release sources/);
    remove("src-tauri/crates/host/paired_stream.rs", /requires .*paired_stream.rs/);
    remove("src-tauri/crates/host/sounds/warm_keys_falling.mp3", /requires .*warm_keys_falling/);
    remove(
      "packages/terminal-tui/tests/fixtures/endpoint-hello-v1.json",
      /requires .*endpoint-hello/,
    );
    remove("packages/terminal-tui/docs/next/api/herdr-api.schema.json", /requires .*schema/);
    const lock = join(root, "packages/terminal-tui/Cargo.lock");
    const another = readFileSync(lock, "utf8").replaceAll(result.herdr, "1".repeat(40));
    writeFileSync(lock, another);
    assert.throws(() => checkWorkerSources(root), /revisions differ/);
  },
);

test(
  "inventory compares a release archive to the exact exported working sources",
  {
    skip: !existsSync(join(repo, ".git")),
  },
  () => {
    const report = workerInventory("HEAD", repo);
    assert.match(report.revision, /^[a-f0-9]{40,64}$/);
    assert.ok("sourceFiles" in report.worktree);
    assert.equal(
      report.ignored.some((name) => name.startsWith("packages/terminal-tui/")),
      false,
    );
    assert.equal(
      report.matches,
      "sourceSha256" in report.release &&
        report.release.sourceSha256 === report.worktree.sourceSha256,
    );
    assert.throws(() => workerInventory("--worktree", repo), /requires a Git/);
  },
);
