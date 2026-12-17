import { expect, it } from "vitest";
import { change, restore } from "./library";
import { inspect } from "./manifest";
import { findSyntax } from "@/shared/lib/editor_syntax";
import { registerSyntaxes } from "./syntax";
import { loadPluginFolder } from "./folder";

const text = JSON.stringify({
  manifestVersion: 2,
  execution: "data",
  id: "editor",
  name: "Editor",
  version: "1.0.0",
  engines: { orca: ">=1.4.246" },
  capabilities: [],
  contributes: {
    syntaxes: [
      {
        id: "short",
        title: "Short",
        scopeName: "source.short",
        path: "short.json",
        extensions: [".ex"],
      },
      {
        id: "long",
        title: "Long",
        scopeName: "source.long",
        path: "long.json",
        extensions: [".ts.ex"],
        filenames: ["example.ex"],
      },
    ],
    iconThemes: [{ id: "stars", title: "Stars", path: "stars.json" }],
  },
});
const files = {
  "short.json": JSON.stringify({ scopeName: "source.short", patterns: [] }),
  "long.json": JSON.stringify({
    scopeName: "source.long",
    patterns: [{ include: "source.short" }],
  }),
  "stars.json": JSON.stringify({
    schemaVersion: 1,
    fileExtensions: { ex: "icon.svg" },
    fileNames: { "Main.ex": "icon.svg" },
  }),
  "icon.svg": '<svg><path fill="currentColor" d="M1 1 L9 6 L1 9 Z"/></svg>',
};

it("preserves the reviewed catalog identity across native map ordering, selection and reload", () => {
  const pin = { commit: "c".repeat(40), contentHash: "a".repeat(64) };
  const release = inspect(text, "catalog", files, pin);
  expect(release.unsupported).toEqual([]);
  const stored = change([], { install: release });
  stored.plugins[0].pin = { contentHash: pin.contentHash, commit: pin.commit };
  stored.plugins[0].assets = Object.fromEntries(Object.entries(files).reverse());
  const { installed } = restore({ revision: 1, state: stored });
  expect(installed[0].release.identity).toBe(release.identity);
  const selected = change(installed, { choose: release.key, kind: "icons", id: "stars" });
  const row = restore({ revision: 2, state: selected }).installed[0];
  expect(row.selected).toEqual({ icons: "stars" });
  expect(row.release.palettes[0].icons).toMatchObject({
    svgs: [files["icon.svg"]],
    fileNames: { "main.ex": 0 },
    fileExtensions: { ex: 0 },
  });
});

it("uses Orca filename precedence, removing a language when its Space changes", () => {
  const release = inspect(text, "file", files);
  const stop = registerSyntaxes([{ enabled: true, release }]);
  try {
    expect(findSyntax("other.EX")?.id).toBe("short");
    expect(findSyntax("dir\\EXAMPLE.ex")?.id).toBe("long");
    expect(findSyntax("dir/index.ts.ex")?.id).toBe("long");
    expect(findSyntax(".ex")).toBeUndefined();
    const disable = registerSyntaxes([{ enabled: false, release }]);
    expect(findSyntax("example.ex")).toBeUndefined();
    disable();
  } finally {
    stop();
  }
});

it.each([
  { "short.json": JSON.stringify({ scopeName: "source.impostor", patterns: [] }) },
  {
    "long.json": JSON.stringify({ scopeName: "source.long", patterns: [{ include: "#missing" }] }),
  },
  { "icon.svg": "<!DOCTYPE svg><svg/>" },
  { "icon.svg": "<svg>" + " ".repeat(65536) + "</svg>" },
  {
    "stars.json": JSON.stringify({ schemaVersion: 1, fileNames: { A: "icon.svg", a: "icon.svg" } }),
  },
])("refuses invalid or incomplete content packs", (patch) => {
  const release = inspect(text, "file", { ...files, ...patch });
  expect(release.unsupported.length).toBeGreaterThan(0);
  expect(() => change([], { install: release })).toThrow();
});

it("loads exactly the declared grammar and icon files from a selected folder", async () => {
  const entries = Object.entries({ "orca-plugin.json": text, ...files }).map(([path, value]) => {
    const bytes = new TextEncoder().encode(value);
    return {
      webkitRelativePath: "example/" + path,
      size: bytes.length,
      text: async () => value,
      arrayBuffer: async () => bytes.buffer,
    };
  });
  const release = await loadPluginFolder(entries);
  expect(release.assets).toEqual(files);
  await expect(loadPluginFolder(entries.slice(0, -1))).rejects.toThrow(/Missing icon/);
});
