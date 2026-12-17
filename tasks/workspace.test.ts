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
    const appRequire = createRequire(resolve(root, "src/desktop/Desktop.tsx"));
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
    resolve(root, "src-tauri/packaging/Entitlements.plist"),
    "utf8",
  );
  assert.doesNotMatch(entitlements, /allow-jit|allow-unsigned-executable-memory/);
});

test("the desktop resolves all SDK entry points from the in-repo workspace before SDK build", () => {
  const sdk = resolve(root, "packages/sdk");
  const manifest = json("packages/sdk/package.json");
  const paths = Object.keys(manifest.exports);
  const names = paths.map((path) => path.replace(/^\./, "@misty/sdk"));
  // Vite uses the module condition, while plain Node consumes built JS.
  const resolved = execFileSync(
    process.execPath,
    [
      "--conditions=module",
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
    const source = typeof entry === "string" ? entry : entry.module;
    if (typeof entry !== "string") {
      assert.match(source, /^\.\/src\/.+\.ts$/);
      assert.equal(entry.types, source);
    }
    assert.equal(realpathSync(files[i]!), realpathSync(resolve(sdk, source)), names[i]);
  }
});
