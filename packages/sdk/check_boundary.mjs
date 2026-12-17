// Shared tools can talk to the host only through the SDK channel.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const forbidden = [
  /^@\//,
  /^@misty\/app(\/|$)/,
  /^@tauri-apps\//,
  /src-tauri/,
  /(^|\/)misty\/src(\/|$)/,
];
const importPattern =
  /(?:import|export)\s[^'"]*?from\s*["']([^"']+)["']|import\s*\(\s*["']([^"']+)["']\s*\)|import\s*["']([^"']+)["']/g;
const problems = [];

const walk = (dir) =>
  readdirSync(dir).flatMap((name) => {
    if (name === "node_modules" || name === "dist") return [];
    const path = join(dir, name);
    return statSync(path).isDirectory() ? walk(path) : [path];
  });

const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
if (manifest.license !== "AGPL-3.0-or-later")
  problems.push(`@misty/sdk: license must be AGPL-3.0-or-later`);
for (const field of [
  "dependencies",
  "peerDependencies",
  "devDependencies",
  "optionalDependencies",
]) {
  for (const name of Object.keys(manifest[field] ?? {})) {
    if (forbidden.some((rule) => rule.test(name))) problems.push(`@misty/sdk: depends on ${name}`);
  }
}
for (const file of walk(join(root, "src")).filter((f) => /\.(ts|tsx|js|mjs)$/.test(f))) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(importPattern)) {
    const spec = match[1] ?? match[2] ?? match[3];
    const where = `${relative(root, file)} imports ${spec}`;
    if (forbidden.some((rule) => rule.test(spec))) problems.push(where);
    else if (
      spec.startsWith(".") &&
      relative(root, resolve(dirname(file), spec)).startsWith("..")
    ) {
      problems.push(`${where} (leaves its package)`);
    }
  }
}

if (problems.length > 0) {
  console.error(
    `misty-sdk must not import host code:\n${problems.map((p) => `  ${p}`).join("\n")}`,
  );
  process.exit(1);
}
console.log("misty-sdk: no host imports.");
