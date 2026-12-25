import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

import { desktopPath, sourcePath, walk } from "./repository_policy";

const sources = walk("src", new Set([".ts", ".tsx"]))
  .map(desktopPath)
  .filter((path) => !/\.test\./.test(path))
  .map((path) => ({ path, text: readFileSync(sourcePath(path), "utf8") }));

const store =
  /\b(?:const|let)\s+([A-Za-z_]\w*)\s*(?::[^=\n]+)?=\s*(?:create|createDeviceSetting)\s*(?:<[^;(]*?>)?\(/g;

/**
 * A store read as a hook is a hook, and React Compiler knows one only by its `use` name. Under any
 * other name it keeps the first call's answer and skips the call after that, which breaks the page
 * on its second render. Tests run without the compiler, so only this one sees it.
 */
it("names every store that is read as a hook with use", () => {
  const wrong = sources.flatMap(({ path, text }) =>
    [...text.matchAll(store)]
      .map((match) => match[1]!)
      .filter((name) => !name.startsWith("use"))
      .flatMap((name) =>
        sources
          .filter(
            (other) =>
              (other.path === path ||
                new RegExp(`import[^;]*\\b${name}\\b[^;]*from`).test(other.text)) &&
              new RegExp(`(?<![\\w.])${name}\\(`).test(other.text),
          )
          .map((other) => `${other.path} calls ${name}`),
      ),
  );
  expect(wrong, wrong.join("\n")).toEqual([]);
});
