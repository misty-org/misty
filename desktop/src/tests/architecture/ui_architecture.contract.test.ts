import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, desktopRoot, sourcePath, walk } from "./repository_policy";
import {
  collectUiViolations,
  nextUiBaseline,
  parseUiBaseline,
  uiExceptionsBaselinePath,
  uiRuleGuidance,
  uiRuleIds,
  uiViolationCounts,
  type UiBaseline,
  type UiRuleId,
} from "./ui_rules";

const extensions = new Set([".ts", ".tsx"]);
const customPropertyDefinitionOwners = new Set([
  "src/desktop/shell/DesktopLayout/docking_geometry.ts",
  "src/features/settings/preferences/app_theme.ts",
  "src/features/agents/methods/AgentWorkspaceFrame.tsx",
  "src/features/agents/connected-apps/app_host_theme.ts",
]);
const allowedSourceRoots = new Set([
  "api",
  "desktop",
  "dev",
  "features",
  "main.tsx",
  "mobile",
  "native",
  "overlay",
  "routing",
  "setup",
  "shared",
  "shell",
  "styles",
  "tests",
]);

describe("UI architecture contract", () => {
  it("frames every in-window page with FramedPage", () => {
    const pages = [
      "src/features/agents/methods/AgentWorkspaceFrame.tsx",
      "src/features/voice/calls/VoiceChannelPage.tsx",
      "src/features/settings/components/DesktopSettingsUI.tsx",
      "src/features/spaces/chat/SpaceChat.tsx",
      "src/features/spaces/tasks/TasksPage.tsx",
    ];
    const failures = pages
      .filter(
        (path) =>
          !existsSync(sourcePath(path)) ||
          !readFileSync(sourcePath(path), "utf8").includes("<FramedPage"),
      )
      .map((path) => `${path}: render the page in a FramedPage from @misty/ui`);
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("keeps behavior tests colocated with their source", () => {
    const failures = walk("src", extensions)
      .map(desktopPath)
      .filter((path) => path.includes("/__tests__/"));
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("keeps the frontend inside the documented top-level layers", () => {
    const failures = walk("src", extensions)
      .map(desktopPath)
      .filter((path) => path !== "src/vite_env.d.ts")
      .map((path) => path.split("/")[1])
      .filter((root) => root && !allowedSourceRoots.has(root));
    expect([...new Set(failures)], failures.join("\n")).toEqual([]);
  });

  it("names .tsx files in PascalCase and every other file in snake_case", () => {
    const kept = new Set(["index", "main"]);
    const failures = walk("src", new Set([".tsx", ".ts", ".css", ".js", ".mjs"]))
      .map(desktopPath)
      .filter((path) => {
        const file = path.split("/").pop()!;
        const [stem, ...rest] = file.split(".");
        if (kept.has(stem) || stem.startsWith("__")) return false;
        const tail = rest.slice(0, -1);
        if (file.endsWith(".tsx")) return !/^[A-Z][A-Za-z0-9]*$/.test(stem);
        return ![stem, ...tail].every((part) => /^[a-z0-9]+(?:_[a-z0-9]+)*$/.test(part));
      })
      .map((path) => `${path}: .tsx files are PascalCase, every other file snake_case`);
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("keeps shared primitives at the UI boundary", () => {
    const failures: string[] = [];
    for (const path of walk("src", extensions)) {
      const relative = desktopPath(path);
      if (relative.endsWith(".test.ts") || relative.endsWith(".test.tsx")) continue;
      const text = readFileSync(path, "utf8");
      if (/from\s+["'](?:@radix-ui\/|radix-ui["'])/.test(text)) {
        failures.push(`${relative}: import Radix only inside @misty/ui`);
      }
      const underneath = /from\s+["'](cmdk|react-resizable-panels|@twemoji\/[\w-]+)["']/.exec(text);
      if (underneath) failures.push(`${relative}: use @misty/ui instead of ${underneath[1]}`);
      if (
        !customPropertyDefinitionOwners.has(relative) &&
        /["']--[a-z][a-z0-9-]*["']\s*:/.test(text)
      ) {
        failures.push(`${relative}: use Tailwind classes instead of CSS custom properties`);
      }
    }
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("centers surfaces with layout, not half-size translates", () => {
    const failures: string[] = [];
    for (const path of walk("src", new Set([...extensions, ".css"]))) {
      const relative = desktopPath(path);
      if (/\.test\.tsx?$/.test(relative)) continue;
      if (/translate-[xy]-1\/2|translate[XY]?\(\s*-?50%/.test(readFileSync(path, "utf8"))) {
        failures.push(`${relative}: center with inset + auto margins instead of translate 50%`);
      }
    }
    expect(failures, failures.join("\n")).toEqual([]);
  });

  it("composes shared UI everywhere, with counts that only fall", () => {
    const baseline = parseUiBaseline(
      JSON.parse(readFileSync(sourcePath(uiExceptionsBaselinePath), "utf8")),
    );
    const known = new Set(baseline.rules);
    const locked = new Set(baseline.locked);
    const fresh = uiRuleIds.filter((id) => !known.has(id));
    const failures = fresh.map(
      (id) => `${id}: new rule; fix every hit, then lock it at zero with --write-baseline`,
    );
    for (const [path, counts] of Object.entries(baseline.files))
      for (const id of Object.keys(counts))
        if (locked.has(id)) failures.push(`${path}: ${id} is locked at zero; it has no exceptions`);
    const found = collectUiViolations(desktopRoot);
    const paths = new Set([...Object.keys(found), ...Object.keys(baseline.files)]);
    for (const path of [...paths].sort()) {
      const counts = found[path] ?? {};
      const allowed = baseline.files[path] ?? {};
      if (!existsSync(sourcePath(path))) {
        failures.push(`${path}: gone; remove it from the baseline`);
        continue;
      }
      for (const id of new Set([...Object.keys(counts), ...Object.keys(allowed)])) {
        if (!uiRuleIds.includes(id as UiRuleId)) {
          failures.push(`${path}: ${id} is no longer a rule; regenerate the baseline`);
          continue;
        }
        const now = counts[id as UiRuleId] ?? 0;
        const before = fresh.includes(id as UiRuleId) || locked.has(id) ? 0 : (allowed[id] ?? 0);
        if (now > before) {
          failures.push(
            `${path}: ${uiRuleGuidance(id as UiRuleId)} [${id}: ${now}, baseline ${before}]`,
          );
        } else if (now === 0) {
          failures.push(`${path}: fixed ${id}; remove it with --write-baseline`);
        }
      }
    }
    expect(failures, failures.join("\n")).toEqual([]);
  });
});

describe("UI rules", () => {
  const count = (path: string, text: string) => uiViolationCounts(path, text);
  const feature = "src/features/example/Example.tsx";

  it("counts every hit, not just whether a file has one", () => {
    expect(count(feature, `<p className="truncate" /><p className="w-full truncate" />`)).toEqual({
      ellipsis: 2,
    });
  });

  it("reads multi-line tags with arrows and nested elements in their attributes", () => {
    const text = `
      <Button
        onClick={() => go(a > b)}
        icon={<Mark title="inner" />}
        variant={busy ? "ghost" : "quiet"}
        size="xs"
      >
        Go
      </Button>`;
    expect(count(feature, text)).toMatchObject({
      "legacy-button-variant": 1,
      "legacy-button-size": 1,
    });
    expect(count(feature, text)["native-title"]).toBeUndefined();
  });

  it("flags the system title on elements and on components that forward it", () => {
    expect(count(feature, `<span title="Full name">x</span>`)["native-title"]).toBe(1);
    expect(count(feature, `<Pressable\n  title="Open"\n/>`)["native-title"]).toBe(1);
    expect(count(feature, `<iframe title="Preview" />`)["native-title"]).toBeUndefined();
    expect(count(feature, `<Dialog title="Rename" />`)["native-title"]).toBeUndefined();
  });

  it("allows the new Button and IconButton API", () => {
    const text = `
      <Button variant="primary" size="lg">Save</Button>
      <IconButton label="Close" variant="overlay" size="sm"><X /></IconButton>
      <MenuTrigger label="Model" variant="quiet" size="md" />`;
    expect(count(feature, text)).toEqual({});
    expect(count(feature, `<Button variant="overlay">x</Button>`)).toEqual({
      "legacy-button-variant": 1,
    });
    expect(count(feature, `<IconButton label="x" size="lg"><X /></IconButton>`)).toEqual({
      "legacy-button-size": 1,
    });
  });

  it("finds buttons that stretch, and allows a row or a tile that fills its place", () => {
    const stretched = { "stretched-button": 1 };
    expect(count(feature, `<Button className="w-full">Save</Button>`)).toEqual(stretched);
    expect(count(feature, `<Button className="mt-2 flex-1">Save</Button>`)).toEqual(stretched);
    expect(count(feature, `<Button className="max-w-(--wide)">Save</Button>`)).toEqual(stretched);
    expect(count(feature, `<Button variant="primary" fill>Save</Button>`)).toEqual(stretched);
    expect(count(feature, `<Button className="self-center">Save</Button>`)).toEqual({});
    expect(count(feature, `<Button variant="quiet" justify="start" fill>Row</Button>`)).toEqual({});
    expect(count(feature, `<MenuTrigger label="Model" className="max-w-full" />`)).toEqual({});
  });

  it("finds fields that pass the shared limit, and allows a wide one", () => {
    const stretched = { "stretched-field": 1 };
    expect(count(feature, `<Input className="max-w-none" />`)).toEqual(stretched);
    expect(count(feature, `<SearchField containerClassName="max-w-full" />`)).toEqual(stretched);
    expect(count(feature, `<div className="[--ui-field-max:100%]" />`)).toEqual(stretched);
    expect(count(feature, `<SearchField wide aria-label="Search" />`)).toEqual({});
    expect(count(feature, `<OptionSelect className="w-50 max-w-full" />`)).toEqual({});
  });

  it("keeps menu rows shared, with icons only where they tell rows apart", () => {
    expect(count(feature, `<MenuItem label="Rename" onSelect={() => rename()} />`)).toEqual({});
    expect(count(feature, `<MenuItem icon={Pencil} label="Rename" />`)).toEqual({});
    expect(count(feature, `<DropdownMenuItem onSelect={go}>Go</DropdownMenuItem>`)).toEqual({
      "raw-menu-row": 1,
    });
    const repeated = `{models.map((model) => (
      <MenuRadioItem key={model.id} icon={Cpu} value={model.id} label={model.id} />
    ))}`;
    expect(count(feature, repeated)).toEqual({ "repeated-menu-icon": 1 });
    const own = `{sorts.map((sort) => (
      <MenuRadioItem key={sort.value} icon={sort.icon} value={sort.value} label={sort.label} />
    ))}`;
    expect(count(feature, own)).toEqual({});
    const options = `options={categories.map((name) => ({ value: name, label: name, icon: Keyboard }))}`;
    expect(count(feature, options)).toEqual({ "repeated-menu-icon": 1 });
    const ownOptions = `options={categories.map((name) => ({ value: name, label: name, icon: icons[name] }))}`;
    expect(count(feature, ownOptions)).toEqual({});
  });

  it("finds bars that wrap, not chip clouds", () => {
    expect(count(feature, `<div className="flex flex-wrap items-center gap-2" />`)).toEqual({
      "ragged-wrap": 1,
    });
    expect(count(feature, `<Toolbar wrap label="Tools" />`)).toEqual({ "ragged-wrap": 1 });
    expect(count(feature, `<div className="mt-2 flex flex-wrap gap-1.5" />`)).toEqual({});
  });

  it("keeps monospace to code views and DuckDuckGo to the search-site recognizers", () => {
    expect(count(feature, `<code className="font-mono">{id}</code>`)).toEqual({
      "mono-outside-code": 1,
    });
    const editor = "src/features/agents/context-panel/editor/EditorPane.tsx";
    expect(count(editor, `<pre className="font-mono" />`)).toEqual({});
    expect(count(feature, `const font = "var(--font-mono)";`)).toEqual({});
    const search = "src/features/agents/context-panel/browser_address.ts";
    expect(count(search, `const home = "https://duckduckgo.com/";`)).toEqual({ duckduckgo: 1 });
    const recognizer = "src/features/agents/programs/search_redirect.ts";
    expect(count(recognizer, `host.endsWith("duckduckgo.com")`)).toEqual({});
  });

  it("finds loading text and loose status words", () => {
    expect(count(feature, `{busy ? "Saving…" : "Save"}`)).toEqual({ "loading-text": 1 });
    expect(count(feature, `<p>Loading...</p>`)).toEqual({ "loading-text": 1 });
    expect(count(feature, `<span className="x">Saved</span>`)).toEqual({ "status-word": 1 });
    expect(count(feature, `<Button onClick={close}>Done</Button>`)).toEqual({});
  });

  it("finds skeleton loaders", () => {
    expect(count(feature, `<ListRowSkeleton label="Chats" />`)).toEqual({ "skeleton-loader": 1 });
    expect(count(feature, `import { Skeleton } from "@misty/ui";`)).toEqual({
      "skeleton-loader": 1,
    });
    expect(count(feature, `<PaneLoading label="Loading chats" inline />`)).toEqual({});
  });

  it("finds one-off pixels, raw colors and leading row icons", () => {
    expect(count(feature, `<div className="w-[320px] md:max-w-[480px] h-8" />`)).toEqual({
      "arbitrary-px": 2,
    });
    expect(count(feature, `<p className="text-cream-muted bg-charcoal-card/50" />`)).toEqual({
      "raw-color-class": 2,
    });
    const row = `import { Folder } from "lucide-react";
      <ListRow>
        <Folder aria-hidden />
        <ListRowButton>Docs</ListRowButton>
      </ListRow>`;
    expect(count(feature, row)).toEqual({ "leading-icon-in-list-row": 1 });
  });

  it("ignores prose in comments", () => {
    expect(count(feature, `// never truncate here\n/* line-clamp-2 */\nconst a = 1;`)).toEqual({});
  });

  it("checks feature stylesheets", () => {
    const css = `
      /* font-size: 13px in a comment doesn't count */
      #root { color: var(--x); }
      .a { font-size: 13px; color: #fff; text-overflow: ellipsis; z-index: 5; }
      .b { font-size: var(--text-meta); font-family: var(--font-mono); }`;
    expect(count("src/features/example/example.css", css)).toEqual({
      "feature-stylesheet": 1,
      "feature-css-rule": 3,
      "css-font-size": 1,
      "css-hex": 1,
      "css-ellipsis": 1,
      "css-mono": 1,
      "css-z": 1,
    });
    expect(count("src/styles/theme.css", css)).toEqual({});
  });
});

describe("UI baseline updates", () => {
  const known = (files: UiBaseline["files"], locked: string[] = []): UiBaseline => ({
    rules: [...uiRuleIds],
    locked,
    files,
  });

  it("lowers counts and drops fixed pairs", () => {
    const update = nextUiBaseline(known({ "src/a.tsx": { ellipsis: 3, "arbitrary-px": 1 } }), {
      "src/a.tsx": { ellipsis: 2 },
    });
    expect(update.baseline.files).toEqual({ "src/a.tsx": { ellipsis: 2 } });
    expect(update.refused).toEqual([]);
    expect(update.lowered).toHaveLength(2);
  });

  it("never adds a pair or raises a count for a rule it already knows", () => {
    const update = nextUiBaseline(known({ "src/a.tsx": { ellipsis: 1 } }), {
      "src/a.tsx": { ellipsis: 4 },
      "src/b.tsx": { "native-title": 1 },
    });
    expect(update.baseline.files).toEqual({ "src/a.tsx": { ellipsis: 1 } });
    expect(update.refused).toEqual([
      "src/a.tsx: ellipsis 4 (allowed 1)",
      "src/b.tsx: native-title 1 (allowed 0)",
    ]);
  });

  it("locks a rule once it reaches zero, and it stays locked", () => {
    const update = nextUiBaseline(known({ "src/a.tsx": { ellipsis: 1 } }), {});
    expect(update.baseline.locked).toContain("ellipsis");
    const again = nextUiBaseline(update.baseline, { "src/a.tsx": { ellipsis: 1 } });
    expect(again.baseline.files).toEqual({});
    expect(again.refused).toEqual(["src/a.tsx: ellipsis 1 (allowed 0)"]);
    expect(again.baseline.locked).toContain("ellipsis");
  });

  it("starts a new rule locked at zero instead of recording today's hits", () => {
    const previous: UiBaseline = {
      rules: uiRuleIds.filter((id) => id !== "ellipsis"),
      locked: [],
      files: {},
    };
    const update = nextUiBaseline(previous, { "src/a.tsx": { ellipsis: 2 } });
    expect(update.newRules).toEqual({ ellipsis: 2 });
    expect(update.baseline.files).toEqual({});
    expect(update.baseline.rules).toEqual(uiRuleIds);
    expect(update.refused).toEqual(["src/a.tsx: ellipsis 2 (allowed 0)"]);
  });
});
