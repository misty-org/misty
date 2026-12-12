import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { mobileGraph } from "./mobile_graph.ts";
import { sourcePath } from "./repository_policy.ts";

const entry = "src/app/Mobile.tsx";
const baselinePath = "src/tests/architecture/fixtures/mobile-boundary-baseline.json";

const engineCode: { area: string; test: RegExp }[] = [
  ...["runs", "engines"].map((part) => ({
    area: `src/features/agents/${part}`,
    test: new RegExp(`^src/features/agents/${part}/`),
  })),
  ...[
    "src/features/agents/local_run.ts",
    "src/features/agents/channel-threads/thread_runner.ts",
  ].map((file) => ({ area: file, test: new RegExp(`^${file.replace(/\./g, "\\.")}$`) })),
];

const desktopOnly: { area: string; test: RegExp }[] = [
  ...["files", "browser", "computer-use", "engine-config", "updater", "app-windows"].map(
    (feature) => ({
      area: `src/features/${feature}`,
      test: new RegExp(`^src/features/${feature}/`),
    }),
  ),
  ...engineCode,
];

const corePlugins = /^plugin:(app|event|image|menu|path|resources|tray|webview|window)\|/;

interface Baseline {
  crossings: string[];
  commands: string[];
}

const baseline = JSON.parse(readFileSync(sourcePath(baselinePath), "utf8")) as Baseline;
const graph = mobileGraph(entry);

function desktopArea(file: string): string | null {
  return desktopOnly.find(({ test }) => test.test(file))?.area ?? null;
}

function areaOf(file: string): string {
  const parts = file.split("/");
  if (parts[1] !== "features") return parts.slice(0, 2).join("/");
  return parts.slice(0, parts[3]?.includes(".") ? 3 : 4).join("/");
}

function rustSource(path: string): string {
  return readFileSync(sourcePath(`src-tauri/src/mobile/${path}`), "utf8");
}

function handlers(source: string): string[] {
  return [...source.matchAll(/generate_handler!\[([^\]]*)\]/g)].flatMap((found) =>
    found[1]
      .split(",")
      .map((name) => name.trim().split("::").pop()!)
      .filter(Boolean),
  );
}

const shellSource = rustSource("mod.rs");
const shellPlugins = new Set([
  "touch",
  ...[...shellSource.matchAll(/tauri_plugin_(\w+)::init\(\)/g)].map((found) =>
    found[1].replace(/_/g, "-"),
  ),
]);
const shellCommands = new Set([
  ...handlers(shellSource),
  ...handlers(rustSource("touch/mod.rs")).map((name) => `plugin:touch|${name}`),
]);

function registered(command: string): boolean {
  if (shellCommands.has(command) || corePlugins.test(command)) return true;
  const plugin = /^plugin:([\w-]+)\|/.exec(command)?.[1];
  return plugin !== undefined && plugin !== "touch" && shellPlugins.has(plugin);
}

function crossings(): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const file of graph.files) {
    const target = desktopArea(file);
    if (!target) continue;
    const chain = graph.chain(file).map((step) => step.split(" ")[0]);
    const into = chain.findIndex((step) => desktopArea(step));
    let from = into - 1;
    while (from >= 0 && !graph.shapes.get(chain[from])?.body) from -= 1;
    if (from < 0) continue;
    const key = `${areaOf(chain[from])} -> ${desktopArea(chain[into])}`;
    if (!found.has(key)) found.set(key, graph.chain(file));
  }
  return found;
}

describe("mobile entrypoint boundary", () => {
  it("follows the phone's imports from its entry", () => {
    expect(graph.files).toContain("src/app/Mobile.tsx");
    expect(graph.files).toContain("src/setup/feature_seams_shared.ts");
    expect(graph.files.length).toBeGreaterThan(100);
  });

  it("never loads the desktop's feature seams", () => {
    expect(graph.files).not.toContain("src/setup/feature_seams_desktop.ts");
  });

  it("never reaches the code that runs engines", () => {
    const reached = graph.files
      .filter((file) => engineCode.some(({ test }) => test.test(file)))
      .map((file) => graph.chain(file).join("\n  -> "));
    expect(
      reached,
      "The phone never runs an engine; reach it through a seam the desktop provides",
    ).toEqual([]);
    const frozen = baseline.crossings.filter((key) =>
      engineCode.some(({ area }) => key.endsWith(`-> ${area}`)),
    );
    expect(frozen, `Engine crossings can't be kept in ${baselinePath}`).toEqual([]);
  });

  it("reaches no desktop-only code past the crossings it already has", () => {
    const found = crossings();
    const known = new Set(baseline.crossings);
    const added = [...found.keys()].filter((key) => !known.has(key));
    const gone = baseline.crossings.filter((key) => !found.has(key));
    expect(
      added.map((key) => `${key}\n  ${found.get(key)!.join("\n  -> ")}`),
      "The phone reaches desktop-only code through a new path; keep it off the phone",
    ).toEqual([]);
    expect(gone, `No longer reached: remove these from ${baselinePath}`).toEqual([]);
  });

  it("invokes only commands the phone shell registers", () => {
    const calls = new Map<string, string>();
    for (const file of graph.files) {
      if (desktopArea(file)) continue;
      for (const { command, line } of graph.shapes.get(file)!.calls)
        if (!registered(command) && !calls.has(command)) calls.set(command, `${file}:${line}`);
    }
    const known = new Set(baseline.commands);
    const added = [...calls].filter(([command]) => !known.has(command));
    const gone = baseline.commands.filter((command) => !calls.has(command));
    expect(
      added.map(([command, at]) => `${command} at ${at}`),
      "The phone calls a command the phone shell (src-tauri/src/mobile) does not register",
    ).toEqual([]);
    expect(gone, `No longer called: remove these from ${baselinePath}`).toEqual([]);
  });

  it("registers every command the phone's own code calls", () => {
    const own = graph.files.filter(
      (file) => file.startsWith("src/app/Mobile") || file.startsWith("src/layouts/MobileLayout/"),
    );
    const missing = own.flatMap((file) =>
      graph.shapes
        .get(file)!
        .calls.filter(({ command }) => !registered(command))
        .map(({ command, line }) => `${command} at ${file}:${line}`),
    );
    expect(missing).toEqual([]);
  });

  it("imports only the Tauri plugins the phone shell has", () => {
    const missing = graph.files.flatMap((file) => {
      const shape = graph.shapes.get(file)!;
      const branches = shape.imports.some(({ spec }) =>
        /(^@\/shared\/platform|\.)\/mobile$/.test(spec),
      );
      return shape.packages
        .map((spec) => /^@tauri-apps\/plugin-([\w-]+)$/.exec(spec)?.[1])
        .filter((plugin): plugin is string => !!plugin && !shellPlugins.has(plugin) && !branches)
        .map((plugin) => `${file} imports @tauri-apps/plugin-${plugin}`);
    });
    expect(missing).toEqual([]);
  });
});
