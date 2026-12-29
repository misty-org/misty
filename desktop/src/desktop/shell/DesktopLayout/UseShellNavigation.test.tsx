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
  type WorkspaceView,
} from "@/features/app-windows";
import { detectShortcutPlatform, dispatchShortcutEvent } from "@/features/shortcuts";
import type { SpaceConversation } from "@/features/spaces";
import { spaceChatPath } from "@/features/spaces/chat/chat_route";
import type { ShellMode } from "./shell_modes";
import { useShellNavigation } from "./use_shell_navigation";

const world = vi.hoisted(() => ({
  account: "",
  channels: [] as Pick<SpaceConversation, "id" | "readable" | "kind">[],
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
    return id && id !== "unavailable" ? { id } : undefined;
  },
  isPrivateAudience: (conversation: { kind: string }) => conversation.kind === "dm",
  useSpaceConversationList: (id: string) => ({ data: id === "alpha" ? world.channels : [] }),
}));

const workspace = useWorkspaceStore.getState;
const active = () => activeLayoutView(workspace().layout);
const views = () => allLayoutViews(workspace().layout);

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
  it("opens Build personally and Social in the Space of the window", () => {
    const { result, openSurface } = setup();
    openSurface("workbench");
    expect(active()?.route).toBe("/build");
    expect(result.current.section).toBe("work");

    openSurface("humans");
    expect(active()?.route).toBe(spaceChatPath("alpha"));
    expect(result.current.section).toBe("chats");
  });

  it("comes back to direct messages when that is where Social was left", () => {
    const { result, openSurface } = setup();
    act(() => result.current.setChatsView("dms"));
    expect(active()?.route).toBe("/chats");
    expect(result.current.chatsView).toBe("dms");
    openSurface("workbench");
    openSurface("humans");
    expect(active()?.route).toBe("/chats");
    act(() => result.current.setChatsView("channels"));
    expect(active()?.route).toBe(spaceChatPath("alpha"));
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
