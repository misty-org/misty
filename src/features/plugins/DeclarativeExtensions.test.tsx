import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { encodeFontDataUri, registerPluginFonts } from "./fonts";
import { loadPluginFolder } from "./folder";
import { change, restore } from "./library";
import { actionIds, inspect } from "./manifest";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  openExternalLink: vi.fn(async () => {}),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: env.openExternalLink,
}));

// Minimal valid WOFF2 header: signature "wOF2" + TrueType flavor 0x00010000
const VALID_WOFF2 = new Uint8Array([0x77, 0x4f, 0x46, 0x32, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]);

afterEach(() => {
  cleanup();
});

describe("Declarative extensions", () => {
  it("maps supported Orca declarative command actions", () => {
    expect(actionIds.size).toBe(14);
    for (const action of [
      "worktree.history.back",
      "worktree.history.forward",
      "workspace.openBoard",
      "workspace.rename",
      "floatingWorkspace.maximize",
      "view.tasks",
      "sidebar.left.toggle",
      "sidebar.sleepingWorkspaces.toggle",
      "tab.rename",
      "sidebar.explorer.toggle",
      "sidebar.search.toggle",
      "sidebar.sourceControl.toggle",
      "sidebar.checks.toggle",
      "sidebar.ports.toggle",
    ]) {
      expect(actionIds.has(action)).toBe(true);
    }
  });

  it("validates WOFF2 fonts, scopes family names, and mounts/unmounts @font-face", () => {
    const manifest = JSON.stringify({
      manifestVersion: 2,
      execution: "data",
      id: "mono-pack",
      name: "Mono Pack",
      version: "1.0.0",
      engines: { orca: ">=1.4.253" },
      capabilities: [],
      contributes: {
        fonts: [{ family: "MistyMono", faces: [{ path: "fonts/mono.woff2", weight: "400" }] }],
      },
    });
    const good = inspect(manifest, "file", {
      "fonts/mono.woff2": encodeFontDataUri("woff2", VALID_WOFF2),
    });
    expect(good.unsupported).toEqual([]);
    expect(good.fonts).toHaveLength(1);
    expect(good.fonts[0].cssFamily).toBe("MistyMono (file.mono-pack)");

    const dispose = registerPluginFonts([{ enabled: true, release: good }]);
    expect(document.querySelector("style[data-misty-plugin-fonts]")?.textContent).toContain(
      "MistyMono (file.mono-pack)",
    );
    dispose();
    expect(document.querySelector("style[data-misty-plugin-fonts]")).toBeNull();

    const bad = inspect(manifest, "file", {
      "fonts/mono.woff2": encodeFontDataUri("woff2", new Uint8Array([0x00, 0x01, 0x02, 0x03])),
    });
    expect(bad.unsupported.length).toBeGreaterThan(0);
  });

  it("allows settings:own and validates/persists plugin settings across updates", () => {
    const makeManifest = (version: string) =>
      JSON.stringify({
        manifestVersion: 2,
        execution: "sandboxed-ui",
        id: "sync-helper",
        name: "Sync Helper",
        version,
        engines: { orca: ">=1.4.300" },
        capabilities: [{ kind: "settings:own" }],
        contributes: {
          settings: [
            { key: "autoSync", title: "Auto sync", type: "boolean", default: false },
            {
              key: "retries",
              title: "Retries",
              type: "integer",
              minimum: 1,
              maximum: 5,
              default: 2,
            },
          ],
        },
      });

    const v1 = inspect(makeManifest("1.0.0"), "file");
    expect(v1.unsupported).toEqual([]);
    const installed = restore({ revision: 1, state: change([], { install: v1 }) }).installed;
    const updatedDoc = change(installed, { setSetting: v1.key, key: "retries", value: 4 });
    const afterSet = restore({ revision: 2, state: updatedDoc }).installed;
    expect(afterSet[0].settings).toEqual({ retries: 4 });
    expect(() => change(afterSet, { setSetting: v1.key, key: "retries", value: 99 })).toThrow();

    const v2 = inspect(makeManifest("1.1.0"), "file");
    const upgraded = restore({
      revision: 3,
      state: change(afterSet, { install: v2 }),
    }).installed;
    expect(upgraded[0].settings).toEqual({ retries: 4 });
  });

  it("loads native misty-extension.json with skills and blocks reserved publishers on local files", async () => {
    const nativeManifest = JSON.stringify({
      manifestVersion: 1,
      id: "acme-skills",
      publisher: "acme",
      name: "Acme Skills",
      version: "1.0.0",
      engines: { misty: ">=0.1.0" },
      execution: "declarative",
      contributes: {
        skills: [{ id: "deploy-check", path: "skills/deploy/SKILL.md" }],
      },
    });
    const skillText =
      "---\nname: Deploy Check\ndescription: Verify release gates\n---\nRun checks.";
    const entries = [
      { path: "misty-extension.json", text: nativeManifest },
      { path: "skills/deploy/SKILL.md", text: skillText },
    ].map(({ path, text }) => {
      const bytes = new TextEncoder().encode(text);
      return {
        webkitRelativePath: `acme-skills/${path}`,
        size: bytes.length,
        text: async () => text,
        arrayBuffer: async () => bytes.buffer,
      };
    });

    const release = await loadPluginFolder(entries);
    expect(release.mistyNative).toBe(true);
    expect(release.unsupported).toEqual([]);
    expect(release.skills).toHaveLength(1);
    expect(release.skills[0]).toMatchObject({
      id: "deploy-check",
      name: "Deploy Check",
      description: "Verify release gates",
    });

    const impersonator = inspect(
      JSON.stringify({
        manifestVersion: 1,
        id: "fake",
        publisher: "misty",
        name: "Fake Official",
        version: "1.0.0",
        engines: { misty: ">=0.1.0" },
        execution: "declarative",
        contributes: {
          commands: [{ id: "go", title: "Go", action: "view.tasks" }],
        },
      }),
      "file",
    );
    expect(impersonator.unsupported.some((msg) => msg.includes("reserved"))).toBe(true);
  });
});
