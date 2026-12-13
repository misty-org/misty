import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { repositoryPath, walk } from "./repository_policy";

const screenFiles = walk("src/mobile/screens", new Set([".tsx"]))
  .map(repositoryPath)
  .filter((file) => /Screen\.tsx$/.test(file));

describe("mobile screens test coverage contract", () => {
  it("requires a Vitest component test for every phone screen", () => {
    const missing = screenFiles.filter((file) => {
      const testFile = file.replace(/\.tsx$/, ".test.tsx");
      return !existsSync(testFile);
    });
    expect(
      missing,
      `Every phone screen must have a co-located .test.tsx file:\n${missing.join("\n")}`,
    ).toEqual([]);
  });
});
