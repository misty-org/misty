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
import { detectShortcutPlatform, dispatchShortcutEvent } from "@/features/shortcuts";
import type { SpaceConversation } from "@/features/spaces";
import { spaceChatPath } from "@/features/spaces/chat/chat_route";
import {
  dedicatedMode,
  globalPagePath,
  lastSocialSection,
  localPagePath,
  socialSectionKey,
  type ShellMode,
} from "./shell_modes";
import { pageContextKey, updatePageSpaceContext } from "./page_space_context";
import { useShellNavigation } from "./use_shell_navigation";

const world = vi.hoisted(() => ({
  account: "",
  channels: [] as Pick<SpaceConversation, "id" | "readable" | "archived_at" | "kind">[],
}));

vi.mock("@/features/agents", () => ({
  useAgentAccountId: () => world.account,
}));
vi.mock("@/features/spaces", () => ({
  get spaceChatPath() {
    return spaceChatPath;
  },
  useWindowSpace: () => {
    const id = spaceWindow().spaceId;
    return id && id !== "unavailable" ? { id, is_personal: id === "mine" } : undefined;
  },
  useSpacesStore: (select: (s: { spaces: { id: string; is_personal?: boolean }[] }) => unknown) =>
    select({
      spaces: [
        { id: "mine", is_personal: true },
        { id: "alpha", is_personal: false },
      ],
    }),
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
    expect(localPagePath("a/b", "automations")).toBe("/spaces/a%2Fb/automations");
    expect(globalPagePath("workbench")).toBe("/work");
    expect(dedicatedMode("/work?from=menu")).toBe("workbench");
    expect(dedicatedMode("/mobile")).toBe("workbench");
    expect(dedicatedMode("/tasks")).toBe("workbench");
    expect(dedicatedMode("/activity")).toBe("workbench");
    expect(dedicatedMode("/spaces/alpha/terminal#pane")).toBe("workbench");
    expect(dedicatedMode("/terminal")).toBe("workbench");
    expect(dedicatedMode("/chats")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/social/misty")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/artifacts")).toBe("humans");
    expect(dedicatedMode("/spaces/alpha/docs/1")).toBe("humans");
    const { result } = setup();
    expect(result.current.mode).toBe("workbench");
    expect(result.current.fallback).toBe("/work");
  });

  it("opens global Work routes and Space-scoped Chats routes cleanly", () => {
    const { result, openSurface } = setup();
    openSurface("workbench");
    expect(active()?.route).toBe("/work");
    expect(result.current.mode).toBe("workbench");

    openSurface("humans");
    expect(active()?.route).toBe(spaceChatPath("mine"));
    expect(result.current.mode).toBe("humans");

    act(() =>
      updatePageSpaceContext(pageContextKey(world.account, "personal", "window-1"), {
        chatsSpaceId: "alpha",
      }),
    );
    openSurface("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
    expect(result.current.mode).toBe("humans");

    openSurface("workbench");
    expect(active()?.route).toBe("/work");
    expect(result.current.mode).toBe("workbench");

    act(() =>
      updatePageSpaceContext(pageContextKey(world.account, "personal", "window-1"), {
        chatsView: "dms",
      }),
    );
    openSurface("humans");
    expect(active()?.route).toBe("/chats");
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
