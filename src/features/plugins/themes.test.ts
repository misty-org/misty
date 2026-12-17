import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { usePluginPalette } from "@misty/ui";
import { terminalTheme } from "@/shared/lib/terminal/appearance";
import { loadPluginFolder } from "./folder";
import { change, restore, type Installation } from "./library";
import { themeLimit } from "./themes";
afterEach(cleanup);
function file(path: string, value: unknown) {
  const text = JSON.stringify(value);
  return {
    webkitRelativePath: path,
    size: new TextEncoder().encode(text).length,
    text: vi.fn(async () => text),
  } as unknown as File;
}
function pack(background = "#102030", version = "1.0.0") {
  return [
    file("Dusk/orca-plugin.json", {
      manifestVersion: 2,
      execution: "data",
      id: "dusk",
      name: "Dusk",
      version,
      engines: { orca: ">=1.4.246" },
      capabilities: [],
      contributes: {
        themes: [{ id: "night", title: "Night", path: "themes/dark.json" }],
        terminalThemes: [{ id: "evening", title: "Evening", path: "themes/term.json" }],
      },
    }),
    file("Dusk/themes/dark.json", {
      schemaVersion: 1,
      base: "dark",
      tokens: { "--background": background, "--foreground": "#ffffff" },
    }),
    file("Dusk/themes/term.json", {
      schemaVersion: 1,
      mode: "dark",
      terminal: { background: "#112233", foreground: "#ffffff", blue: "#aabbcc" },
    }),
    file("Dusk/unrelated.json", { private: true }),
  ] as const;
}
function edit(installed: Installation[], action: Parameters<typeof change>[1]) {
  return restore({ revision: 1, state: JSON.parse(JSON.stringify(change(installed, action))) })
    .installed;
}
it("imports only declared files and scopes theme selection, upgrades and rollback to a library", async () => {
  const files = pack();
  const release = await loadPluginFolder(files);
  expect(release.unsupported).toEqual([]);
  expect(files[3].text).not.toHaveBeenCalled();
  const installed = edit([], { install: release });
  const app = edit(installed, { choose: release.key, kind: "app", id: "night" });
  const selected = edit(app, { choose: release.key, kind: "terminal", id: "evening" });
  expect(selected[0]?.selected).toEqual({ app: "night", terminal: "evening" });
  expect(installed[0]?.selected).toEqual({});
  const disabled = edit(selected, { toggle: release.key });
  expect(disabled[0]?.enabled).toBe(false);
  expect(() => edit(disabled, { choose: release.key, kind: "terminal", id: "evening" })).toThrow(
    /unavailable/,
  );
  const upgrade = edit(selected, { install: await loadPluginFolder(pack("#002133", "1.0.1")) });
  expect(upgrade[0]?.release.identity).not.toBe(release.identity);
  const rolled = edit(upgrade, { rollback: release.key });
  expect(rolled[0]?.release.identity).toBe(release.identity);
  expect(rolled[0]?.selected).toEqual(selected[0]?.selected);
});
it("restores app and xterm colors when leaving the active Space", async () => {
  const { palettes } = await loadPluginFolder(pack());
  const doc = document.documentElement.style;
  const saved = doc.getPropertyValue("--misty-theme-bg");
  const original = terminalTheme();
  const hook = renderHook(
    (enabled: boolean) =>
      usePluginPalette(
        enabled ? palettes[0]?.colors : undefined,
        enabled ? palettes[1]?.colors : undefined,
      ),
    { initialProps: true },
  );
  expect(doc.getPropertyValue("--misty-theme-bg")).toBe("#102030");
  expect(terminalTheme().background).toBe("#112233");
  expect(terminalTheme().blue?.toLowerCase()).toBe("#aabbcc");
  hook.rerender(false);
  expect(doc.getPropertyValue("--misty-theme-bg")).toBe(saved);
  expect(terminalTheme()).toEqual(original);
});
it("disallows unsafe colors, missing, ambiguous, out-of-root or oversized assets", async () => {
  for (const invalid of ["#ffffff", "url(file:///private/notes)"]) {
    const release = await loadPluginFolder(pack(invalid));
    expect(release.unsupported.length).toBeGreaterThan(0);
    expect(() => edit([], { install: release })).toThrow();
  }
  const files = pack();
  await expect(loadPluginFolder([files[0]])).rejects.toThrow(/Missing/);
  await expect(loadPluginFolder([...files, files[1]])).rejects.toThrow(/Duplicate/);
  await expect(loadPluginFolder([...files, file("Other/unrelated.json", {})])).rejects.toThrow(
    /one plugin folder/,
  );
  await expect(loadPluginFolder([...files, file("Dusk/../notes", {})])).rejects.toThrow(
    /one plugin folder/,
  );
  const huge = file("Dusk/themes/dark.json", "a".repeat(themeLimit));
  await expect(loadPluginFolder([files[0], huge, files[2]])).rejects.toThrow(/16 KB/);
  expect(huge.text).not.toHaveBeenCalled();
});
