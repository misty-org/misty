import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  activeLayoutView,
  allLayoutViews,
  spaceWindow,
  startWorkspaceSides,
  switchSpaceWindow,
  useProfileWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { useMistyPanelStore } from "@/features/agents/panel/misty_panel_store";
import { detectShortcutPlatform, dispatchShortcutEvent } from "@/features/shortcuts";
import type { SpaceConversation } from "@/features/spaces";
import { spaceChatConversationPath, spaceChatPath } from "@/features/spaces/chat/chat_route";
import { dedicatedMode, localPagePath, readModeChoice, type ShellMode } from "./shell_modes";
import { useShellNavigation } from "./use_shell_navigation";

const world = vi.hoisted(() => ({
  account: "",
  panelConversation: undefined as string | undefined,
  channels: [] as Pick<SpaceConversation, "id" | "readable" | "archived_at" | "kind">[],
}));

vi.mock("@/features/agents", () => ({
  useAgentAccountId: () => world.account,
  get useMistyPanelStore() {
    return useMistyPanelStore;
  },
}));
vi.mock("@/features/spaces", () => ({
  get spaceChatPath() {
    return spaceChatPath;
  },
  getPanelConversation: (spaceId: string) =>
    spaceId === "alpha" ? world.panelConversation : undefined,
  useWindowSpace: () => {
    const id = spaceWindow().spaceId;
    return id && id !== "unavailable" ? { id, is_personal: id === "mine" } : undefined;
  },
  useSpaceConversationList: (id: string) => ({ data: id === "alpha" ? world.channels : [] }),
}));

const workspace = useWorkspaceStore.getState;
const active = () => activeLayoutView(workspace().layout);
const views = () => allLayoutViews(workspace().layout);
const add = (route: string) => workspace().addSurface(workspaceSurfaceFromRoute(route)!);

function setup() {
  const open = vi.fn((view: WorkspaceView) => {
    workspace().focusView(view.id);
  });
  const { result, rerender } = renderHook(() => useShellNavigation(open));
  const switchMode = (mode: ShellMode) => act(() => result.current.switchMode(mode));
  return { result, rerender, switchMode, open };
}

let stop: () => void;
let sequence = 0;
beforeEach(() => {
  world.account = `account-${++sequence}`;
  world.channels = [];
  world.panelConversation = undefined;
  useMistyPanelStore.setState({ chatOpen: false });
  useProfileWindowStore.setState({
    windowId: "window-1",
    profile: { id: "personal", name: "Personal", order: 0 },
  });
  workspace().reset();
  switchSpaceWindow("alpha");
  stop = startWorkspaceSides();
});
afterEach(() => {
  cleanup();
  stop();
  workspace().reset();
  switchSpaceWindow(null);
});

describe("shell modes", () => {
  it("restores only validated choices and never trusts a stored destination as a route", () => {
    expect(readModeChoice({ mode: "old" })).toBeUndefined();
    expect(
      readModeChoice({
        mode: "humans",
        previous: "unknown",
        views: { humans: "view-id", terminal: "x".repeat(161), workbench: 7, other: "other" },
        route: "/spaces/foreign/docs/1",
      }),
    ).toEqual({ mode: "humans", views: { humans: "view-id" } });
    expect(localPagePath("a/b", "terminal")).toBe("/spaces/a%2Fb/terminal");
    expect(dedicatedMode("/home/workbench?from=menu")).toBe("workbench");
    expect(dedicatedMode("/spaces/alpha/agents/a")).toBe("workbench");
    expect(dedicatedMode("/spaces/alpha/terminal#pane")).toBe("terminal");
    expect(dedicatedMode("/spaces/alpha/docs/terminal")).toBeNull();
  });

  it("keeps independent defaults, mode labels and live tabs on each Space and Personal side", () => {
    const { result, switchMode } = setup();
    expect(result.current.modeForSpace("alpha")).toBe("Chat");
    switchMode("terminal");
    const terminal = active();
    expect(terminal?.route).toBe("/spaces/alpha/terminal");
    act(() => switchSpaceWindow("beta"));
    expect(result.current.mode).toBe("humans");
    expect(result.current.modeForSpace("alpha")).toBe("Shell");
    expect(result.current.fallback).toBe(spaceChatPath("beta"));
    switchMode("workbench");
    expect(active()?.route).toBe("/spaces/beta/workbench");
    act(() => switchSpaceWindow(null));
    expect(result.current.fallback).toBe("/home");
    switchMode("terminal");
    expect(active()?.route).toBe("/home/terminal");
    act(() => switchSpaceWindow("alpha"));
    expect(result.current.modeForSpace("beta")).toBe("Studio");
    expect(result.current.fallback).toBe("/spaces/alpha/terminal");
    expect(active()?.id).toBe(terminal?.id);
    expect(views()).toHaveLength(1);
  });

  it("opens Personal Home for a personal Space with an ID", () => {
    switchSpaceWindow("mine");
    const { result, switchMode } = setup();
    expect(result.current.fallback).toBe("/home");
    switchMode("workbench");
    expect(active()?.route).toBe("/spaces/mine/workbench");
    switchMode("humans");
    expect(active()?.route).toBe("/home");
  });

  it("scopes saved mode choices to the account, profile and window", () => {
    const { result, switchMode, rerender } = setup();
    switchMode("terminal");
    act(() => switchSpaceWindow("beta"));
    const mode = () => result.current.modeForSpace("alpha");
    const account = world.account;
    world.account = "another-account";
    rerender();
    expect(mode()).toBe("Chat");
    world.account = account;
    rerender();
    expect(mode()).toBe("Shell");
    act(() => useProfileWindowStore.setState({ windowId: "window-2" }));
    expect(mode()).toBe("Chat");
    act(() =>
      useProfileWindowStore.setState({
        windowId: "window-1",
        profile: { id: "other", name: "Other", order: 1 },
      }),
    );
    expect(mode()).toBe("Chat");
    act(() =>
      useProfileWindowStore.setState({ profile: { id: "personal", name: "Personal", order: 0 } }),
    );
    expect(mode()).toBe("Shell");
  });

  it("uses the previous-mode keyboard binding to alternate between live tabs without touching an editor", () => {
    const editor = add("/spaces/alpha/docs/draft");
    workspace().updateViewState(editor.id, { draft: "unsaved" });
    const { result, switchMode } = setup();
    switchMode("workbench");
    const workbench = active();
    switchMode("terminal");
    const terminal = active();
    const previous = () => {
      const mac = detectShortcutPlatform() === "macos";
      const event = new KeyboardEvent("keydown", {
        key: "Y",
        code: "KeyY",
        shiftKey: true,
        metaKey: mac,
        ctrlKey: !mac,
        cancelable: true,
      });
      act(() => {
        expect(dispatchShortcutEvent(event)).toBe(true);
      });
      expect(event.defaultPrevented).toBe(true);
    };
    previous();
    expect(active()?.id).toBe(workbench?.id);
    expect(result.current.mode).toBe("workbench");
    previous();
    expect(active()?.id).toBe(terminal?.id);
    expect(views()).toHaveLength(3);
    switchMode("humans");
    expect(active()).toMatchObject({
      id: editor.id,
      route: editor.route,
      state: { draft: "unsaved" },
    });
  });

  it("keeps shared destinations in the mode of the selected technical tab", () => {
    const { result, switchMode } = setup();
    switchMode("workbench");
    const workbench = active()!;
    switchMode("terminal");
    act(() => {
      workspace().focusView(workbench.id);
    });
    act(() => {
      add("/spaces/alpha/artifacts");
    });
    expect(result.current.mode).toBe("workbench");
    switchMode("humans");
    expect(result.current.mode).toBe("humans");
    act(() => switchSpaceWindow("beta"));
    expect(result.current.mode).toBe("humans");
  });

  it("does nothing when reselecting the active mode in a document", () => {
    const editor = add("/spaces/alpha/docs/draft");
    const { switchMode, open } = setup();
    switchMode("humans");
    expect(open).not.toHaveBeenCalled();
    expect(active()?.id).toBe(editor.id);
    expect(views()).toHaveLength(1);
  });

  it("does not reopen a closed editor or replace a live terminal with its fallback", () => {
    const editor = add("/spaces/alpha/docs/draft");
    const { switchMode } = setup();
    switchMode("terminal");
    const terminal = active();
    act(() => {
      workspace().closeView(editor.id);
    });
    switchMode("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
    expect(views().map((v) => v.id)).not.toContain(editor.id);
    expect(workspace().closedItems[0]?.view.id).toBe(editor.id);
    switchMode("terminal");
    expect(active()?.id).toBe(terminal?.id);
  });

  it("rejects a remembered tab reused for another Space", () => {
    const editor = add("/spaces/alpha/docs/draft");
    const { switchMode } = setup();
    switchMode("terminal");
    act(() => workspace().updateViewRoute(editor.id, "/spaces/beta/docs/private"));
    switchMode("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
    expect(active()?.id).not.toBe(editor.id);
  });

  it("ignores stale Space actions and missing memberships", () => {
    const { result, open, switchMode } = setup();
    const stale = result.current.switchMode;
    act(() => switchSpaceWindow("beta"));
    act(() => stale("terminal"));
    act(() => switchSpaceWindow("unavailable"));
    switchMode("workbench");
    expect(open).not.toHaveBeenCalled();
    expect(views()).toHaveLength(0);
    expect(result.current.mode).toBe("humans");
  });

  it("discards commands captured by a previous account or window in the same Space", () => {
    const { result, open, rerender } = setup();
    const fromAccount = result.current.switchMode;
    const account = world.account;
    world.account = "new-owner";
    rerender();
    act(() => fromAccount("terminal"));
    const fromWindow = result.current.switchMode;
    act(() => useProfileWindowStore.setState({ windowId: "window-2" }));
    act(() => fromWindow("workbench"));
    expect(open).not.toHaveBeenCalled();
    expect(views()).toHaveLength(0);
    expect(result.current.mode).toBe("humans");
    act(() => useProfileWindowStore.setState({ windowId: "window-1" }));
    expect(result.current.mode).toBe("humans");
    world.account = account;
    rerender();
    expect(result.current.mode).toBe("humans");
  });

  it("expands the readable panel conversation into Team and keeps the editor tab intact", () => {
    world.channels = [{ id: "design", readable: true, kind: "text" }];
    world.panelConversation = "design";
    const editor = add("/spaces/alpha/docs/draft");
    const { switchMode } = setup();
    switchMode("workbench");
    act(() => useMistyPanelStore.setState({ chatOpen: true }));
    switchMode("humans");
    expect(useMistyPanelStore.getState().chatOpen).toBe(false);
    expect(active()?.route).toBe(spaceChatConversationPath("alpha", "design"));
    expect(views().find((view) => view.id === editor.id)?.route).toBe(editor.route);
  });

  it("opens the Space chat list if the panel conversation is no longer readable", () => {
    world.channels = [{ id: "design", kind: "text", readable: false }];
    world.panelConversation = "design";
    const { switchMode } = setup();
    switchMode("workbench");
    act(() => useMistyPanelStore.setState({ chatOpen: true }));
    switchMode("humans");
    expect(useMistyPanelStore.getState().chatOpen).toBe(false);
    expect(active()?.route).toBe(spaceChatPath("alpha"));
  });

  it("falls back when a voice channel loses access while the terminal is active", () => {
    world.channels = [{ id: "huddle", kind: "voice", readable: true }];
    add("/spaces/alpha/voice/huddle");
    const { switchMode, rerender } = setup();
    switchMode("terminal");
    world.channels = [{ id: "huddle", kind: "voice", readable: false }];
    rerender();
    switchMode("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
  });

  it("returns to a readable Team conversation with its existing tab state", () => {
    world.channels = [{ id: "design", kind: "text", readable: true }];
    const chat = add(spaceChatConversationPath("alpha", "design"));
    workspace().updateViewState(chat.id, { draft: "pending" });
    const { switchMode } = setup();
    switchMode("terminal");
    switchMode("humans");
    expect(active()).toMatchObject({ id: chat.id, state: { draft: "pending" } });
    expect(views()).toHaveLength(2);
  });

  it.each([
    ["revoked", [{ id: "design", kind: "text", readable: false }]],
    ["archived", [{ id: "design", kind: "text", archived_at: "2026-01-01T00:00:00Z" }]],
    ["missing", []],
  ] as const)("skips chat when restoring Chat if the conversation is %s", (_, channels) => {
    world.channels = [{ id: "design", kind: "text", readable: true }];
    const chat = add(spaceChatConversationPath("alpha", "design"));
    const { switchMode, rerender } = setup();
    switchMode("workbench");
    world.channels = [...channels];
    rerender();
    switchMode("humans");
    expect(active()?.id).not.toBe(chat.id);
    expect(active()?.route).toBe(spaceChatPath("alpha"));
  });

  it("restores a readable agent channel in Chat mode", () => {
    world.channels = [{ id: "design", kind: "agent", readable: true }];
    const chat = add(spaceChatConversationPath("alpha", "design"));
    const { switchMode } = setup();
    switchMode("workbench");
    switchMode("humans");
    expect(active()?.id).toBe(chat.id);
  });
});
