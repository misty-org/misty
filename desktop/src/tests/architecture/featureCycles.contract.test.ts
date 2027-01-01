import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, importedPath, sourcePath, walk } from "./repositoryPolicy";

const featureRoot = "src/features/";
const sourceFiles = walk("src/features", new Set([".ts", ".tsx"]))
  .map(desktopPath)
  .filter((path) => !/\.(test|testFixtures|test_fixtures|acceptance)\.|test-support/.test(path));

const specifier = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])([^"']+)\1/g;

function featureOf(path: string): string | null {
  return path.startsWith(featureRoot) ? path.slice(featureRoot.length).split("/")[0] : null;
}

interface Edge {
  from: string;
  to: string;
  file: string;
  path: string;
}

const edges: Edge[] = sourceFiles.flatMap((file) => {
  const own = featureOf(file);
  const text = readFileSync(sourcePath(file), "utf8");
  return [...text.matchAll(specifier)].flatMap((match) => {
    const path = importedPath(file, match[2]);
    const other = path && featureOf(path);
    return path && own && other && other !== own ? [{ from: own, to: other, file, path }] : [];
  });
});

/** From the pages down to what they all stand on. A feature imports only those after it, so there is no loop. */
const order = [
  "bots",
  "automations",
  "build",
  "hub",
  "spaces",
  "agents",
  "browser",
  "files",
  "calendar",
  "account",
  "settings",
];

/** How many imports still go up that list since features were joined. They only fall, and no pair is added. */
const upward: Record<string, number> = {
  "account -> agents": 4,
  "account -> build": 1,
  "account -> spaces": 5,
  "agents -> bots": 1,
  "agents -> build": 25,
  "agents -> spaces": 4,
  "automations -> bots": 1,
  "build -> automations": 1,
  "build -> bots": 6,
  "hub -> bots": 1,
  "hub -> build": 1,
  "settings -> account": 1,
  "settings -> agents": 4,
  "settings -> build": 4,
  "settings -> spaces": 2,
};

/** How many imports still reach into the folders of another feature. They only fall. */
const reachingIn = 106;

describe("feature layering contract", () => {
  it("sees the imports between features", () => {
    expect(edges.length).toBeGreaterThan(100);
  });

  it("knows where every feature stands", () => {
    const found = new Set(sourceFiles.map(featureOf).filter((name) => name && !name.includes(".")));
    expect([...found].sort()).toEqual([...order].sort());
  });

  it("imports only features further down, so there is no loop", () => {
    const counts: Record<string, number> = {};
    for (const { from, to } of edges)
      if (order.indexOf(to) < order.indexOf(from)) {
        const pair = `${from} -> ${to}`;
        counts[pair] = (counts[pair] ?? 0) + 1;
      }
    expect(counts, "Lower the count here when an import goes; never raise it").toEqual(upward);
  });

  it("reaches another feature only through its index or a file at its root", () => {
    const failures = edges
      .filter(({ path }) => path.slice(featureRoot.length).split("/").length > 2)
      .filter(({ path }) => !/^src\/features\/[^/]+\/index$/.test(path))
      .filter(({ file }) => !/\.css$/.test(file))
      .filter(({ file, path }) => !isLazy(file, path))
      .map(({ file, path }) => `${file} -> ${path}`);
    expect(failures.length, failures.join("\n")).toBe(reachingIn);
  });
});

function isLazy(file: string, path: string): boolean {
  const text = readFileSync(sourcePath(file), "utf8");
  return [...text.matchAll(specifier)].some(
    (match) =>
      importedPath(file, match[2]) === path &&
      /import\s*\(\s*$/.test(
        text.slice(0, match.index! + match[0].length).replace(/["'][^"']*["']$/, ""),
      ),
  );
}
