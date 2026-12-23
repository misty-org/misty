import { readFileSync } from "node:fs";
import { dirname, posix } from "node:path";
import { describe, expect, it } from "vitest";

import { desktopPath, sourcePath, walk } from "./repository_policy";

const sourceFiles = walk("src", new Set([".ts", ".tsx", ".mts"])).map(desktopPath);

const specifier =
  /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+|\bvi\.(?:mock|doMock|unmock|importActual|importMock)\(\s*)(["'])(\.\.\/[^"']*)\1/g;
const glob = /\bimport\.meta\.glob\(\s*(\[[^\]]*\]|["'][^"']*["'])/g;

function climbs(file: string, spec: string): boolean {
  return posix.normalize(posix.join(dirname(file), spec)).startsWith("src/");
}

describe("import paths contract", () => {
  it("reaches another folder inside src through @/, never a trail of ../", () => {
    const failures = sourceFiles.flatMap((file) => {
      const text = readFileSync(sourcePath(file), "utf8");
      const specs = [...text.matchAll(specifier)].map((match) => match[2]);
      const patterns = [...text.matchAll(glob)].flatMap((match) =>
        [...match[1].matchAll(/["'](\.\.\/[^"']*)["']/g)].map((entry) => entry[1]),
      );
      return [...specs, ...patterns]
        .filter((spec) => climbs(file, spec))
        .map((spec) => `${file}: ${spec}`);
    });
    expect(failures, failures.join("\n")).toEqual([]);
  });
});
