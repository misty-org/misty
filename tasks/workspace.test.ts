import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, realpathSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { test } from "node:test";

const root = resolve(import.meta.dirname, "..");
const json = (path: string) => JSON.parse(readFileSync(resolve(root, path), "utf8"));

test("features share the host React runtime", () => {
  const host = json("package.json");
  for (const name of ["react", "react-dom"]) {
    assert.match(host.dependencies[name], /^19\./);
    const hostRequire = createRequire(resolve(root, "package.json"));
    const appRequire = createRequire(resolve(root, "desktop/src/desktop/Desktop.tsx"));
    assert.equal(hostRequire.resolve(name), appRequire.resolve(name));
  }
});

test("owned tooling is TypeScript", () => {
  const inspect = (directory: string) => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      if (
        ["node_modules", "target", "dist", ".build"].includes(entry.name) ||
        entry.isSymbolicLink()
      )
        continue;
      const path = resolve(directory, entry.name);
      if (entry.isDirectory()) inspect(path);
      else assert.equal(entry.name.endsWith(".mjs"), false, path);
    }
  };
  inspect(resolve(root, "tasks"));
});

test("the app needs none of the JIT rights a bundled Node did", () => {
  const entitlements = readFileSync(
    resolve(root, "desktop/src-tauri/packaging/Entitlements.plist"),
    "utf8",
  );
  assert.doesNotMatch(entitlements, /allow-jit|allow-unsigned-executable-memory/);
});

test("the app resolves every @misty/runtime entry point to its source", () => {
  const runtime = resolve(root, "packages/runtime");
  const manifest = json("packages/runtime/package.json");
  const paths = Object.keys(manifest.exports);
  const names = paths.map((path) => path.replace(/^\./, "@misty/runtime"));
  const resolved = execFileSync(
    process.execPath,
    [
      "--input-type=module",
      "--eval",
      'import { fileURLToPath } from "node:url"; console.log(JSON.stringify(process.argv.slice(1).map(name => fileURLToPath(import.meta.resolve(name)))))',
      ...names,
    ],
    { cwd: root, encoding: "utf8" },
  );
  const files = JSON.parse(resolved) as string[];
  for (const [i, path] of paths.entries()) {
    const entry = manifest.exports[path];
    const source = typeof entry === "string" ? entry : entry.default;
    if (typeof entry !== "string") {
      assert.match(source, /^\.\/src\/.+\.ts$/);
      assert.equal(entry.types, source);
    }
    assert.equal(realpathSync(files[i]!), realpathSync(resolve(runtime, source)), names[i]);
  }
});
