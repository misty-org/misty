import { beforeEach, describe, expect, it, vi } from "vitest";
import { usePreviewTarget } from "@/features/work/preview_target";

const workspaceMocks = vi.hoisted(() => ({
  writeDevicePreference: vi.fn(),
  openSettings: vi.fn(),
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
            instanceKey: "memory",
            title: "Memory",
            route: "/memory",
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

vi.mock("@/features/settings/preference_access", () => ({
  effectiveValues: () => ({}),
  useDevicePreferences: { getState: () => ({ state: {} }) },
  writeDevicePreference: workspaceMocks.writeDevicePreference,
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
      "appearance.compact_sidebar",
      "appearance.font_size",
      "appearance.theme",
      "editor.line_numbers",
      "editor.minimap",
      "editor.tab_size",
      "editor.word_wrap",
      "notifications.sound",
    ]);

    await expect(host.updateSettings?.({ "appearance.theme": "dark" })).resolves.toEqual({
      updated: ["appearance.theme"],
    });
    expect(workspaceMocks.writeDevicePreference).toHaveBeenCalledWith("appearance.theme", "dark");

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

    for (const removed of ["/automations", "/plugins", "/activity", "/shell"]) {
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

  it("opens preview with url alone (without requiring terminalId) and rejects external or unhosted previews", async () => {
    const missingTarget = await previewHandler(
      "open",
      { url: "http://localhost:3000" },
      { spaceId: "sp-1", agent: null },
    );
    expect(missingTarget.isError).toBe(true);

    const openSpy = vi.fn();
    usePreviewTarget.setState({
      target: {
        scope: "s",
        workspace: "ws-1",
        view: "v-1",
        root: "/tmp/repo",
        open: openSpy,
      },
    });

    const badOrigin = await previewHandler(
      "open",
      { url: "https://example.com" },
      { spaceId: "sp-1", agent: null },
    );
    expect(badOrigin.isError).toBe(true);
    expect(openSpy).not.toHaveBeenCalled();

    const ok = await previewHandler(
      "open",
      { url: "http://localhost:5173/dashboard" },
      { spaceId: "sp-1", agent: null },
    );
    expect(ok.isError).toBeFalsy();
    expect(openSpy).toHaveBeenCalledWith("mode-terminal-preview-ws-1", "http://localhost:5173");
  });
});
