import { beforeEach, describe, expect, it, vi } from "vitest";
import { usePreviewTarget } from "@/features/work/preview_target";

const workspaceMocks = vi.hoisted(() => ({
  writeDevicePreference: vi.fn(),
  openSettings: vi.fn(),
  invoke: vi.fn(),
  terminals: vi.fn(async (): Promise<unknown[]> => []),
  selectTab: vi.fn(),
  focusView: vi.fn(),
  layout: {
    activeTabId: "tab-1",
    focusedPaneId: "pane-1",
    root: {
      type: "split" as const,
      id: "split-1",
      direction: "horizontal" as const,
      ratio: 0.5,
      first: {
        type: "leaf" as const,
        id: "pane-1",
        activeViewId: "view-cal",
        views: [
          {
            id: "view-cal",
            surfaceId: "work",
            groupKey: "tool:work",
            instanceKey: "calendar",
            title: "Calendar",
            route: "/calendar",
            sidebarVisible: true,
            state: {},
            createdAt: 1,
            lastFocusedAt: 1,
          },
        ],
      },
      second: {
        type: "leaf" as const,
        id: "pane-2",
        activeViewId: "view-mem",
        views: [
          {
            id: "view-mem",
            surfaceId: "work",
            groupKey: "tool:work",
            instanceKey: "files",
            title: "Files",
            route: "/files",
            sidebarVisible: true,
            state: {},
            createdAt: 2,
            lastFocusedAt: 2,
          },
        ],
      },
    },
    tabs: [] as unknown[],
  },
}));

workspaceMocks.layout.tabs = [
  {
    id: "tab-1",
    title: "Calendar",
    root: workspaceMocks.layout.root,
    focusedPaneId: "pane-1",
  },
];

vi.mock("@/features/settings/preference_access", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  writeDevicePreference: workspaceMocks.writeDevicePreference,
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: workspaceMocks.invoke }));
vi.mock("@/features/agents", () => ({
  readResourceSessions: workspaceMocks.terminals,
}));

vi.mock("@/features/settings", () => ({
  isSettingsSection: () => true,
  openSettings: workspaceMocks.openSettings,
}));

vi.mock("@/features/app-windows", async (actual) => {
  const real = await actual<Record<string, unknown>>();
  return {
    ...real,
    useWorkspaceStore: {
      getState: () => ({
        layout: workspaceMocks.layout,
        selectTab: workspaceMocks.selectTab,
        focusView: workspaceMocks.focusView,
        closeTab: vi.fn(),
        closeView: vi.fn(),
        splitPane: vi.fn(),
        updateSplitRatio: vi.fn(),
      }),
    },
  };
});

import {
  ALLOWED_SETTING_KEYS,
  createAppControlHost,
  createWindowActionHandlers,
  loadWindowToolRouter,
  previewHandler,
} from "./use_misty_domain_tools";

beforeEach(() => {
  vi.clearAllMocks();
  usePreviewTarget.setState({ target: undefined });
});

describe("app control host security and navigation", () => {
  it("enforces the exact explicit settings allowlist and rejects sensitive keys", async () => {
    const host = createAppControlHost();
    expect([...ALLOWED_SETTING_KEYS].sort()).toEqual([
      "app.appearance.reduce_motion",
      "app.appearance.theme",
      "app.diffs.color_scheme",
      "app.diffs.layout",
      "app.diffs.wrap",
      "app.zoom",
    ]);

    await expect(host.updateSettings?.({ "app.appearance.theme": "dark" })).resolves.toEqual({
      updated: ["app.appearance.theme"],
    });
    expect(workspaceMocks.writeDevicePreference).toHaveBeenCalledWith(
      "app.appearance.theme",
      "dark",
    );
    await expect(host.updateSettings?.({ "app.zoom": "big" })).rejects.toThrow(
      /"big" is not a value of app\.zoom.*a number from 0\.5 to 3\.3/,
    );
    expect(workspaceMocks.writeDevicePreference).toHaveBeenCalledTimes(1);

    for (const forbidden of [
      "agents.turn_cost_cap",
      "agents.nested_worker_max_depth",
      "agents.resume_after_limit",
      "remote.allow_control",
      "account.password",
      "security.two_factor",
    ]) {
      await expect(host.updateSettings?.({ [forbidden]: true })).rejects.toThrow(
        /cannot be modified by agents/,
      );
    }
  });

  it("rejects removed desktop pages and focuses an already-open valid page instead of failing", () => {
    const host = createAppControlHost();

    for (const removed of ["/plugins", "/activity", "/shell"]) {
      expect(() => host.navigate?.(removed)).toThrow(/not a valid Misty desktop page/);
    }

    const res = host.navigate?.("/calendar") as {
      opened: string;
      focused: boolean;
      viewId: string;
    };
    expect(res.opened).toBe("/calendar");
    expect(res.focused).toBe(true);
    expect(res.viewId).toBe("view-cal");
    expect(workspaceMocks.selectTab).toHaveBeenCalledWith("tab-1");
    expect(workspaceMocks.focusView).toHaveBeenCalledWith("view-cal");
  });

  it("returns pane tree IDs in uiState", () => {
    const host = createAppControlHost();
    const state = host.uiState() as {
      paneIds: string[];
      splitIds: string[];
      paneTrees: unknown[];
    };
    expect(state.paneIds).toEqual(["pane-1", "pane-2"]);
    expect(state.splitIds).toEqual(["split-1"]);
    expect(state.paneTrees).toHaveLength(1);
  });

  const ctx = { spaceId: "sp-1", agent: null };
  const answer = async (action: string, input: Record<string, unknown> = {}) => {
    const result = await previewHandler(action, input, ctx);
    const text = String((result.content[0] as { text: string }).text);
    return { failed: Boolean(result.isError), text, read: () => JSON.parse(text) };
  };
  const openProject = () => {
    const open = vi.fn();
    usePreviewTarget.setState({
      target: { scope: "s", workspace: "ws-1", view: "v-1", root: "/tmp/repo", open },
    });
    workspaceMocks.terminals.mockResolvedValue([
      { id: "mode-terminal-1", folder: "/tmp/repo", label: "npm run dev" },
      { id: "mode-terminal-2", folder: "/tmp/other", label: "other" },
      { id: "mode-terminal-scratch-3", folder: "/tmp/repo", label: "scratch" },
    ]);
    workspaceMocks.invoke.mockResolvedValue([
      { terminalId: "mode-terminal-1", origin: "http://localhost:5173", localPreview: true },
      { terminalId: "mode-terminal-1", origin: "https://example.com" },
      { terminalId: "mode-terminal-9", origin: "http://localhost:9000" },
    ]);
    return open;
  };

  it("lists the dev servers that run in the open project's terminals", async () => {
    expect((await answer("list")).read().previews).toEqual([]);
    openProject();
    expect((await answer("list")).read()).toEqual({
      workspace: "ws-1",
      root: "/tmp/repo",
      previews: [{ url: "http://localhost:5173", terminal: "npm run dev" }],
    });
    expect(workspaceMocks.invoke).toHaveBeenCalledWith("project_terminal_ports", {
      modeScope: "s",
      device: false,
      terminalIds: ["mode-terminal-1"],
    });
    workspaceMocks.terminals.mockResolvedValue([]);
    const none = (await answer("list")).read();
    expect(none.previews).toEqual([]);
    expect(none.note).toMatch(/browser_open/);
  });

  it("opens a preview only of a server a terminal of the project runs", async () => {
    expect((await answer("open", { url: "http://localhost:3000" })).failed).toBe(true);

    const open = openProject();
    expect((await answer("open", { url: "https://example.com" })).failed).toBe(true);
    const unknown = await answer("open", { url: "http://localhost:3000" });
    expect(unknown.failed).toBe(true);
    expect(unknown.text).toContain("Running now: http://localhost:5173");
    expect(open).not.toHaveBeenCalled();

    const opened = await answer("open", { url: "http://127.0.0.1:5173/dashboard" });
    expect(opened.failed).toBe(false);
    expect(opened.read().opened).toBe("http://localhost:5173");
    expect(open).toHaveBeenCalledWith("mode-terminal-1", "http://localhost:5173");
  });

  it("lazily initializes only window domains (app, build, preview, theme) and degrades cleanly on router failure", () => {
    const router = loadWindowToolRouter();
    expect(router).not.toBeNull();
    expect(router?.tools().map((t) => t.name)).toEqual([
      "help",
      "app",
      "build",
      "preview",
      "theme",
    ]);

    const handlers = createWindowActionHandlers(createAppControlHost());
    expect(Object.keys(handlers).sort()).toEqual([
      "app.navigate",
      "app.notify",
      "app.settings_get",
      "app.settings_update",
      "app.ui_state",
      "build.add_folder",
      "build.create_thread",
      "build.list_folders",
      "build.list_threads",
      "build.open_thread",
      "preview.list",
      "preview.open",
      "theme.get",
      "theme.set",
    ]);

    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    try {
      const broken = loadWindowToolRouter(() => {
        throw new Error("corrupt catalog");
      });
      expect(broken).toBeNull();
      expect(errorSpy).toHaveBeenCalledOnce();
    } finally {
      errorSpy.mockRestore();
    }
  });
});
