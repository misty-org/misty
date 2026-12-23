import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, sourcePath, walkAppCrate } from "./repository_policy";

const helper = /^src-tauri\/src\/browser\/app_windows(\.rs|\/)/;
const knownNames = "src-tauri/src/config/known_names.rs";

describe("Profile window labels contract", () => {
  it('names no window "main" outside the profile windows helper', () => {
    const failures = walkAppCrate("src-tauri/src", new Set([".rs"]))
      .map((path) => [desktopPath(path), readFileSync(path, "utf8")] as const)
      .filter(([path]) => !helper.test(path) && path !== knownNames)
      .flatMap(([path, text]) =>
        text
          .split("\n")
          .map((line, index) => [index + 1, line] as const)
          // A checkout named after Git's main branch is not a window.
          .filter(([, line]) => line.includes('"main"') && !line.includes("checkout_id:"))
          .map(([line]) => `${path}:${line}`),
      );
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("gives app windows window labels in the capabilities, never main", () => {
    const capability = JSON.parse(
      readFileSync(sourcePath("src-tauri/capabilities/default.json"), "utf8"),
    ) as {
      webviews: string[];
    };
    expect(capability.webviews).toContain("window-*");
    expect(capability.webviews).not.toContain("incognito-*");
    expect(capability.webviews).not.toContain("main");
  });
});
