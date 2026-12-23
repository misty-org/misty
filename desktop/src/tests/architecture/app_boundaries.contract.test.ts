import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, sourcePath, walk } from "./repository_policy";

const sourceFiles = walk("src", new Set([".ts", ".tsx", ".mts"]))
  .map(desktopPath)
  .filter((file) => !/\.test\.tsx?$/.test(file));

const importSpec = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])([^"']+)\1/g;

function importsOf(file: string): string[] {
  const text = readFileSync(sourcePath(file), "utf8");
  return [...text.matchAll(importSpec)].map((match) => match[2]);
}

function violations(prefix: string, forbidden: RegExp[]): string[] {
  return sourceFiles
    .filter((file) => file.startsWith(prefix))
    .flatMap((file) =>
      importsOf(file)
        .filter((spec) => forbidden.some((pattern) => pattern.test(spec)))
        .map((spec) => `${file} -> ${spec}`),
    );
}

describe("app boundaries contract", () => {
  it("keeps desktop/ from importing mobile/", () => {
    expect(violations("src/desktop/", [/^@\/mobile(\/|$)/])).toEqual([]);
  });

  it("keeps mobile/ from importing desktop/", () => {
    expect(violations("src/mobile/", [/^@\/desktop(\/|$)/])).toEqual([]);
  });

  it("keeps features/ from importing desktop/ or mobile/", () => {
    expect(violations("src/features/", [/^@\/desktop(\/|$)/, /^@\/mobile(\/|$)/])).toEqual([]);
  });
});
