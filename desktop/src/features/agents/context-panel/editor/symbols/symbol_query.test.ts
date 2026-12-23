import { expect, it, vi } from "vitest";
import { resolveSymbols, type EditorSymbols } from "./symbol_query";
import { parseSymbols } from "./symbol_syntax";
import { buildRelativeImportCandidates } from "./symbol_imports";

function fixture(files: Record<string, string> = {}, relative = "src/main.ts") {
  return {
    relative,
    index: vi.fn(async () => Object.keys(files)),
    search: vi.fn(async (query: string, _sensitive: boolean, _include: string) =>
      Object.entries(files)
        .filter(([, text]) => text.toLowerCase().includes(query.toLowerCase()))
        .map(([path, text]) => ({ path, text })),
    ),
    drafts: vi.fn(() => new Map<string, string>()),
    read: vi.fn(async (path: string) => files[path]),
    open: vi.fn(),
  } satisfies EditorSymbols;
}
const request = (
  text: string,
  query: string,
  action: Parameters<typeof resolveSymbols>[1]["action"] = "definition",
) => ({
  action,
  query,
  text,
  cursor: text.lastIndexOf(query),
  signal: new AbortController().signal,
});

it("finds the nearest visible declaration, excludes unrelated blocks and preserves UTF-16 columns", async () => {
  const source = fixture();
  const text =
    'const item=0;\nfunction unrelated() { const item=1; }\nfunction current(){ "🌿"; const item=2; return item; }';
  const results = await resolveSymbols(source, request(text, "item"));
  expect(results).toMatchObject([
    { line: 3, column: text.split("\n")[2].indexOf("item") + 1, name: "item", kind: "variable" },
  ]);
  expect(source.search).not.toHaveBeenCalled();
});
it("resolves aliases through indexed .js → .ts candidates using the unsaved target before disk", async () => {
  const source = fixture({
    "lib/engine.ts": "export function previous(){}",
    "other.ts": "const start = 5;",
  });
  source.drafts.mockReturnValue(new Map([["lib/engine.ts", "\nexport function start() {}"]]));
  const specifier = "../lib/engine.js";
  const text = `import {start as run} from "${specifier}";\nrun();`;
  expect(await resolveSymbols(source, request(text, "run"))).toMatchObject([
    { relative: "lib/engine.ts", name: "start", line: 2, column: 17 },
  ]);
  expect(source.read).not.toHaveBeenCalled();
  expect(source.search).not.toHaveBeenCalled();
});
it("rejects import escapes, unindexed matches, absolute modules and comment lookalikes", async () => {
  expect(buildRelativeImportCandidates("src/main.ts", "../../outside", "ecmascript")).toEqual([]);
  const source = fixture();
  const escape = "../../outside";
  for (const text of [
    `import {run} from '${escape}'; run()`,
    `import {run} from '/outside'; run()`,
    `import {run} from './missing'; run()`,
    `// import {run} from './file';\nrun()`,
  ]) {
    expect(await resolveSymbols(source, request(text, "run"))).toEqual([]);
  }
  expect(source.read).not.toHaveBeenCalled();
});
it("counts live identifier uses, skips comments, quoted text, stale disk contents and other languages", async () => {
  const source = fixture({
    "src/other.ts": "run(); run(); // run",
    "src/edited.ts": "run();",
    "src/other.py": "run()",
  });
  source.drafts.mockReturnValue(
    new Map([
      ["src/edited.ts", "stop();"],
      ["src/unsaved.tsx", "export const demo = run();"],
    ]),
  );
  const text = 'function run() {}\n"run"; // run\nrun();';
  const results = await resolveSymbols(source, request(text, "run", "references"));
  expect(results.map((hit) => hit.relative + ":" + hit.line + ":" + hit.column)).toEqual([
    "src/main.ts:1:10",
    "src/main.ts:3:1",
    "src/other.ts:1:1",
    "src/other.ts:1:8",
    "src/unsaved.tsx:1:21",
  ]);
  expect(source.read).toHaveBeenCalledExactlyOnceWith("src/other.ts");
  expect(await resolveSymbols(source, request(text + "\n// run", "run", "references"))).toEqual([]);
});
it("ranks exact declarations over test files and substring matches from the whole workspace", async () => {
  const source = fixture({
    "src/item.test.ts": "const item = 3;",
    "app.py": "def item(): pass",
    "src/items.js": "const items = [];",
    "notes.ts": "// item",
  });
  const results = await resolveSymbols(
    source,
    request("const moreItems = 4;", "item", "workspace"),
  );
  expect(results.map((hit) => hit.name)).toEqual(["item", "item", "items", "moreItems"]);
  expect(results[0].relative).toBe("app.py");
  expect(source.search).toHaveBeenCalledWith("item", false, expect.stringContaining("*.py"));
});
it("aborts stale requests before any candidate reads and bounds work on large results", async () => {
  const source = fixture(
    Object.fromEntries(
      Array.from({ length: 80 }, (_, i) => ["src/file" + i + ".ts", "const demo = 3;"]),
    ),
  );
  const control = new AbortController();
  source.search.mockImplementationOnce(async () => {
    control.abort();
    return [{ path: "src/file1.ts", text: "demo" }];
  });
  expect(
    await resolveSymbols(source, { ...request("", "demo", "workspace"), signal: control.signal }),
  ).toEqual([]);
  expect(source.read).not.toHaveBeenCalled();
  await resolveSymbols(source, request("", "demo", "workspace"));
  expect(source.read).toHaveBeenCalledTimes(16);
});
it.each([
  ["sample.rs", "pub fn greet() {}", "function"],
  ["sample.go", "package main; func greet() {}", "function"],
  ["sample.java", "class Sample { void greet() {} }", "method"],
  ["sample.py", "def greet():\n  pass", "function"],
  ["sample.cpp", "int greet() {return 5;}", "function"],
  ["sample.tsx", "export const greet = () => <div/>;", "function"],
  ["sample.php", "<?php function greet() {}", "function"],
])("builds an outline from the built-in parser for %s", async (relative, text, kind) => {
  const { sites } = await parseSymbols({ relative, text, signal: new AbortController().signal });
  expect(sites.find((row) => row.name === "greet")).toMatchObject({ name: "greet", kind });
});

it("follows two explicit module hops and renamed public definitions, skips source comments and cycles", async () => {
  const source = fixture({
    "src/api/index.ts": `// export * from "./fake";\nexport * from "./cycle"; export * from "./api";`,
    "src/api/fake.ts": "export const run=0",
    "src/api/cycle.ts": `export * from "./index";`,
    "src/api/api.ts": `export {execute as run} from "./inner.js";`,
    "src/api/inner.ts": "\nexport const execute = () => 2;",
  });
  const results = await resolveSymbols(source, request(`import {run} from './api'; run();`, "run"));
  expect(results).toMatchObject([{ relative: "src/api/inner.ts", name: "execute", line: 2 }]);
  expect(source.read.mock.calls.map(([path]) => path)).toEqual([
    "src/api/index.ts",
    "src/api/cycle.ts",
    "src/api/api.ts",
    "src/api/inner.ts",
  ]);
  expect(source.search).not.toHaveBeenCalled();
});

it("matches default imported classes and Python package aliases against the native file list", async () => {
  const js = fixture({ "src/client.ts": "\nexport default class UserClient {}" });
  expect(
    await resolveSymbols(js, request("import Client from './client'; new Client();", "Client")),
  ).toMatchObject([{ relative: "src/client.ts", name: "UserClient", line: 2 }]);
  const py = fixture({ "src/client/__init__.py": "class UserClient:\n  pass" }, "src/service.py");
  expect(
    await resolveSymbols(
      py,
      request("from .client import UserClient as Client\nClient()", "Client"),
    ),
  ).toMatchObject([{ relative: "src/client/__init__.py", name: "UserClient", line: 1 }]);
  expect(py.search).not.toHaveBeenCalled();
});
