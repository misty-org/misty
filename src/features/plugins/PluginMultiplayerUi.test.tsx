import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commandRegistry } from "@/features/commands";
import { createComponentsHost } from "./components_host";
import { createCustomEditorSession } from "./custom_editor_session";
import { inspect } from "./manifest";
import { PluginCustomEditorView } from "./PluginCustomEditorView";
import { PluginPanelHost } from "./PluginPanelHost";
import { activatePlugins } from "./PluginRuntime";
import {
  findPluginCustomEditor,
  registerPluginSurfaces,
  type PluginCustomEditorEntry,
  type PluginPanelEntry,
} from "./plugin_surfaces";
import {
  extensionAppId,
  extensionToolInternalName,
  registerExtensionTools,
} from "./plugin_tools_bridge";
import { pluginScope } from "./index";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  openExternalLink: vi.fn(async () => {}),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: env.openExternalLink,
}));

beforeEach(() => {
  vi.clearAllMocks();
  env.invoke.mockResolvedValue({ ok: true });
});

afterEach(() => {
  cleanup();
});

describe("Plugin tier-2 UI and SDK multiplayer editors", () => {
  it("unlocks sandboxed-ui panels, customEditors, tui panes, and tools while blocking worker/hooks/vmRecipes", () => {
    const manifest = JSON.stringify({
      manifestVersion: 1,
      id: "arch-board",
      publisher: "acme",
      name: "Arch Board",
      version: "1.0.0",
      engines: { misty: ">=0.2.0" },
      execution: "sandboxed-ui",
      capabilities: [{ kind: "sdk:room" }, { kind: "tui:pane" }],
      contributes: {
        panels: [
          { id: "summary", title: "Summary", ui: "components", entry: "dist/panel.mjs" },
          {
            id: "tui-view",
            title: "Board TUI",
            ui: "tui",
            placement: "popup",
            command: ["gh", "dash"],
          },
        ],
        customEditors: [
          {
            id: "board",
            title: "Architecture Board",
            extensions: [".arch.json"],
            entry: "dist/editor.html",
            frame: "isolated",
            sdkRoom: true,
          },
        ],
        tools: [{ name: "add_node", summary: "Add node", safety: "write" }],
      },
    });
    const release = inspect(manifest, "file", {
      "dist/panel.mjs": "export default () => null;",
      "dist/editor.html": "<!doctype html><h1>Board</h1>",
    });
    expect(release.unsupported).toEqual([]);
    expect(release.tuiPanels).toHaveLength(1);
    expect(release.sdkRoomEditorIds).toEqual(["board"]);
    expect(release.declaredTools).toHaveLength(1);
    expect(release.mistyCapabilities).toEqual(["sdk:room", "tui:pane"]);

    // Missing vmRecipes file is rejected until the recipe artifact is supplied
    const vmBlocked = inspect(
      JSON.stringify({
        manifestVersion: 2,
        id: "vm-recipe-ext",
        publisher: "acme",
        name: "VM Recipe",
        version: "1.0.0",
        engines: { orca: ">=1.8.0" },
        execution: "declarative",
        capabilities: [],
        contributes: {
          vmRecipes: [{ path: "vm/ubuntu-dev.json" }],
        },
      }),
      "file",
    );
    expect(vmBlocked.unsupported.length).toBeGreaterThan(0);

    // Custom editor matching respects built-in option-only files vs custom multi-segment extensions
    const dispose = registerPluginSurfaces([{ enabled: true, release }]);
    try {
      const matched = findPluginCustomEditor("docs/system.arch.json");
      expect(matched?.contribution.id).toBe("board");
      expect(matched?.priority).toBe("default");
      expect(matched?.sdkRoom).toBe(true);
    } finally {
      dispose();
    }
  });

  it("enforces basename-only init, monotonic versions, conflict, too_large, not_permitted, and undo", () => {
    const applied: string[] = [];
    const session = createCustomEditorSession({
      filePath: "/Users/alice/secret/repo/diagram.arch.json",
      initialContent: '{"nodes":[]}',
      contentKind: "text",
      readOnly: false,
      maxBytes: 64,
      onApply: (next) => applied.push(next),
    });

    const init = session.initMessage();
    expect(init.fileName).toBe("diagram.arch.json");
    expect(JSON.stringify(init)).not.toContain("/Users/alice");
    expect(init.version).toBe(1);

    // Valid edit
    expect(session.applyEdit({ baseVersion: 1, content: '{"nodes":[1]}' })).toEqual({
      ok: true,
      version: 2,
    });
    expect(applied).toEqual(['{"nodes":[1]}']);

    // Stale baseVersion -> conflict
    expect(session.applyEdit({ baseVersion: 1, content: '{"nodes":[2]}' })).toEqual({
      ok: false,
      code: "conflict",
      currentVersion: 2,
    });

    // Oversized -> too_large
    expect(session.applyEdit({ baseVersion: 2, content: "x".repeat(128) })).toEqual({
      ok: false,
      code: "too_large",
    });

    // Undo restores previous content
    expect(session.undo()).toEqual({ ok: true, version: 3 });
    expect(session.getContent()).toBe('{"nodes":[]}');

    // Read-only -> not_permitted
    session.setReadOnly(true);
    expect(session.applyEdit({ baseVersion: 3, content: "{}" })).toEqual({
      ok: false,
      code: "not_permitted",
    });
  });

  it("refuses silent downgrade for frame: isolated and renders Pause/Fast/Undo for sdkRoom editors", () => {
    const editor: PluginCustomEditorEntry = {
      editorKey: "file.arch-board:board",
      pluginKey: "file.arch-board",
      pluginName: "Arch Board",
      contribution: {
        id: "board",
        title: "Architecture Board",
        extensions: [".arch.json"],
        filenames: [],
        entry: "dist/editor.html",
        frame: "isolated",
      },
      priority: "default",
      contentKind: "text",
      frame: "isolated",
      sdkRoom: true,
      assets: { "dist/editor.html": "<h1>Board</h1>" },
    };

    render(
      <PluginCustomEditorView
        editor={editor}
        filePath="design/system.arch.json"
        content="{}"
        active
        isolatedAvailable={false}
        activeAgents={[{ id: "claude-1", name: "Claude" }]}
        source={<div>Source View</div>}
        onChange={vi.fn()}
        onToggleSource={vi.fn()}
      />,
    );

    expect(screen.getByText("Isolated desktop frame required")).toBeTruthy();
    expect(screen.getByText("Multiplayer room")).toBeTruthy();
    expect(screen.getByText("Claude")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Fast" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
  });

  it("retains last good tree in components host on invalid render and launches TUI panels via host_plugin_invoke", async () => {
    const host = createComponentsHost("doc-1");
    const first = host.handleGuestMessage({
      evt: "ui.render",
      document: "doc-1",
      revision: 1,
      tree: { type: "Text", children: ["Good tree"] },
    });
    expect(first.ack?.accepted).toBe(true);
    expect(first.state.tree).toEqual({ type: "Text", children: ["Good tree"] });

    const bad = host.handleGuestMessage({
      evt: "ui.render",
      document: "doc-1",
      revision: 2,
      tree: { type: "ScriptTag", children: ["evil"] },
    });
    expect(bad.ack?.accepted).toBe(false);
    expect(bad.state.tree).toEqual({ type: "Text", children: ["Good tree"] });
    expect(bad.state.error).toContain("Unsupported UI component");

    const tuiPanel: PluginPanelEntry = {
      panelKey: "file.pr-radar:tui:dash",
      pluginKey: "file.pr-radar",
      pluginName: "PR Radar",
      id: "dash",
      title: "PR TUI",
      ui: "tui",
      placement: "popup",
      command: ["gh", "dash"],
    };
    render(<PluginPanelHost panel={tuiPanel} />);
    fireEvent.click(screen.getByRole("button", { name: "Launch in Shell" }));
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("host_plugin_invoke", {
        name: "file.pr-radar",
        method: "pane:dash",
        paramsJson: JSON.stringify({ placement: "popup", command: ["gh", "dash"] }),
      }),
    );
  });

  it("registers app.misty.ext.* tools via space_app_tools_standby and exposes panels in Command Palette", () => {
    const release = inspect(
      JSON.stringify({
        manifestVersion: 1,
        id: "pr-radar",
        publisher: "acme",
        name: "PR Radar",
        version: "1.0.0",
        engines: { misty: ">=0.2.0" },
        execution: "sandboxed-ui",
        capabilities: [{ kind: "sdk:room" }],
        contributes: {
          panels: [{ id: "inbox", title: "PR Inbox", ui: "html", entry: "index.html" }],
          tools: [{ name: "refresh", summary: "Refresh PRs", safety: "read" }],
        },
      }),
      "file",
      { "index.html": "<h1>PRs</h1>" },
    );
    expect(extensionAppId("pr-radar")).toBe("ext-pr-radar");
    expect(extensionToolInternalName("pr-radar", "refresh")).toBe("app.misty.ext.pr-radar.refresh");

    const scope = pluginScope("user-1", "default", "space-9");
    const disposeTools = registerExtensionTools([{ enabled: true, release }], scope);
    expect(env.invoke).toHaveBeenCalledWith("space_app_tools_standby", {
      appId: "ext-pr-radar",
      spaceId: "space-9",
      tools: [
        {
          name: "refresh",
          description: "Refresh PRs",
          inputSchema: { type: "object", properties: {} },
          annotations: { readOnlyHint: true },
        },
      ],
    });
    disposeTools();
    expect(env.invoke).toHaveBeenCalledWith("space_app_tools_withdraw", { appId: "ext-pr-radar" });

    const disposeRuntime = activatePlugins([{ enabled: true, release }], true, scope);
    try {
      const panelCmd = commandRegistry
        .getSnapshot()
        .find((c) => c.id === "plugin:panel:file.pr-radar:inbox");
      expect(panelCmd).toBeTruthy();
    } finally {
      disposeRuntime();
    }
  });
});
