import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";

const here = dirname(fileURLToPath(import.meta.url));
const runtime = join(here, "../crates/page-runtime");
const catalog = readFileSync(
  join(here, "../../desktop/src-tauri/crates/misty-agents/src/tools/catalog.rs"),
  "utf8",
);
const offered = new Set(
  [...catalog.matchAll(/spec\(\w+, "browser", "(\w+)"/g)].map(([, action]) => `browser_${action}`),
);

const texts = [join(runtime, "ts/harness"), join(runtime, "src")].flatMap((folder) =>
  readdirSync(folder)
    .filter((name) => /\.(?:ts|rs)$/.test(name))
    .map((name) => ({ name, text: readFileSync(join(folder, name), "utf8") })),
);

// An error's code is a string of its own. Anything else that looks like a tool is one the agent is told to use.
it("tells an agent only of browser tools that exist", () => {
  expect(offered).toContain("browser_click");
  const unknown = texts.flatMap(({ name, text }) =>
    [...text.matchAll(/(?<!["\w])browser_[a-z_]+/g)]
      .filter(([tool]) => !offered.has(tool))
      .map(([tool]) => `${name}: ${tool}`),
  );
  expect(unknown).toEqual([]);
});
