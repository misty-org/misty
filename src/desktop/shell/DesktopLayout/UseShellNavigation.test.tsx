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
import {
  dedicatedMode,
  globalPagePath,
  lastSocialSection,
  localPagePath,
  socialSectionKey,
  type ShellMode,
} from "./shell_modes";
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
  const openSurface = (target: ShellMode) => act(() => result.current.openSurface(target));
  return { result, rerender, openSurface, open };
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

describe("shell navigation (route-driven, no modes)", () => {
  it("derives surface strictly from route and defaults startup fallback to Work", () => {
    expect(localPagePath("a/b", "terminal")).toBe("/spaces/a%2Fb/terminal");
    expect(globalPagePath("workbench")).toBe("/home/workbench");
    expect(dedicatedMode("/home/workbench?from=menu")).toBe("workbench");
    expect(dedicatedMode("/home/mobile")).toBe("workbench");
    expect(dedicatedMode("/home/agent-tasks")).toBe("workbench");
    expect(dedicatedMode("/home/activity")).toBe("workbench");
    expect(dedicatedMode("/spaces/alpha/terminal#pane")).toBe("terminal");
    expect(dedicatedMode("/home/terminal")).toBe("terminal");
    expect(dedicatedMode("/home/friends")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/social/misty")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/artifacts")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/docs/1")).toBe("humans");
    const { result } = setup();
    expect(result.current.mode).toBe("workbench");
    expect(result.current.fallback).toBe("/home/workbench");
  });

  it("opens global Work/Shell routes and Space-scoped Chats routes cleanly", () => {
    const { result, openSurface } = setup();
    openSurface("terminal");
    expect(active()?.route).toBe("/home/terminal");
    expect(result.current.mode).toBe("terminal");
    expect(result.current.terminalFocused).toBe(true);

    openSurface("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
    expect(result.current.mode).toBe("humans");

    openSurface("workbench");
    expect(active()?.route).toBe("/home/workbench");
    expect(result.current.mode).toBe("workbench");

    act(() => switchSpaceWindow(null));
    openSurface("humans");
    expect(active()?.route).toBe("/home/friends");
    expect(result.current.mode).toBe("humans");
  });

  it("remembers lastSocialSection (chats vs library) per Space", () => {
    setup();
    act(() => {
      add("/spaces/alpha/artifacts");
    });
    expect(lastSocialSection.get(socialSectionKey(world.account, "personal", "alpha"))).toBe(
      "library",
    );
    act(() => {
      add(spaceChatPath("alpha"));
    });
    expect(lastSocialSection.get(socialSectionKey(world.account, "personal", "alpha"))).toBe(
      "chats",
    );
  });

  it("closes the side chat panel and opens its readable channel when switching to Chats", () => {
    world.panelConversation = "c-1";
    world.channels = [{ id: "c-1", readable: true, archived_at: null, kind: "text" }];
    useMistyPanelStore.setState({ chatOpen: true });
    const { openSurface } = setup();
    openSurface("humans");
    expect(useMistyPanelStore.getState().chatOpen).toBe(false);
    expect(active()?.route).toBe(spaceChatConversationPath("alpha", "c-1"));
  });

  it("jumps to the previously focused tab on app.previous_mode", () => {
    const { openSurface } = setup();
    openSurface("workbench");
    const workView = active();
    openSurface("humans");
    const chatView = active();
    expect(views().length).toBe(2);
    expect(active()?.id).toBe(chatView?.id);
    const mac = detectShortcutPlatform() === "macos";
    act(() => {
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", { key: "y", shiftKey: true, metaKey: mac, ctrlKey: !mac }),
      );
    });
    expect(active()?.id).toBe(workView?.id);
  });
});
