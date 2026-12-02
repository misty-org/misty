import { cleanup, renderHook } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { chatSideColumn, threadsColumn } from "./ChatSideColumn";
import { useChatSidePanel } from "./chat_side_panel_store";
import { useSpaceChatAccess } from "./hooks/use_space_chat_access";
import { loadSpaceMembers } from "./load_space_members";
import { homeChatSpace, useOpenSpaceChat } from "./use_open_space_chat";
import type * as ReactRouterDomModule from "react-router-dom";

const windows = vi.hoisted(() => ({
  addSurface: vi.fn((request: { route: string }) => ({ route: request.route })),
  fromRoute: vi.fn((route: string) => (route.includes("bad") ? null : { route })),
}));
const navigate = vi.hoisted(() => vi.fn());

vi.mock("@/features/app-windows", () => ({
  workspaceSurfaceFromRoute: windows.fromRoute,
  useWorkspaceStore: { getState: () => ({ addSurface: windows.addSurface }) },
}));
vi.mock("react-router-dom", async (importOriginal) => ({
  ...(await importOriginal<typeof ReactRouterDomModule>()),
  useNavigate: () => navigate,
}));
vi.mock("./components/ChatMemberList", () => ({ ChatMemberList: () => null }));
vi.mock("./components/ChatPinnedList", () => ({
  ChatPinnedHeader: () => null,
  ChatPinnedList: () => null,
}));
vi.mock("./components/ChatThreadsList", () => ({
  ChatThreadsHeader: () => null,
  ChatThreadsList: () => null,
}));

beforeEach(() => {
  navigate.mockReset();
  windows.addSurface.mockClear();
  useChatSidePanel.getState().reset();
});

afterEach(cleanup);

const space = (id: string, extra: Partial<Space> = {}) =>
  ({ id, name: id, role: "member", ...extra }) as Space;

describe("the chat's side panel", () => {
  it("shows one view at a time", () => {
    const panel = useChatSidePanel.getState();
    panel.openThread("root", undefined, true);
    expect(useChatSidePanel.getState()).toMatchObject({
      threadRootId: "root",
      threadFromList: true,
    });
    panel.openPinned();
    expect(useChatSidePanel.getState()).toMatchObject({ pinnedOpen: true, threadRootId: "" });
    panel.openThreadsList();
    expect(useChatSidePanel.getState()).toMatchObject({ threadsListOpen: true, pinnedOpen: false });
    panel.closeThreadsList();
    panel.openThread("r2");
    expect(useChatSidePanel.getState().threadFromList).toBe(false);
    panel.closeThread();
    panel.openPinned();
    panel.closePinned();
    expect(useChatSidePanel.getState()).toMatchObject({
      threadRootId: "",
      threadsListOpen: false,
      pinnedOpen: false,
    });
  });

  it("picks the column beside the chat", () => {
    const base = {
      spaceId: "s",
      conversationId: "c",
      restricted: false,
      membersShown: false,
      search: { open: false, header: null, content: null },
      thread: null,
      pinnedOpen: false,
    };
    expect(
      chatSideColumn({ ...base, search: { open: true, header: null, content: null } })?.id,
    ).toBe("search");
    expect(chatSideColumn({ ...base, thread: { id: "thread" } as never })?.id).toBe("thread");
    expect(chatSideColumn({ ...base, pinnedOpen: true })?.id).toBe("pinned");
    expect(chatSideColumn(base)).toBeNull();
    expect(chatSideColumn({ ...base, membersShown: true })).toBeNull();
    expect(chatSideColumn({ ...base, membersShown: true, space: space("s") })?.id).toBe("members");
    expect(
      chatSideColumn({
        ...base,
        membersShown: true,
        dm: { group: false, members: "profile" as ReactNode },
      })?.id,
    ).toBe("profile");
    expect(
      chatSideColumn({ ...base, membersShown: true, dm: { group: true, members: "list" } })?.id,
    ).toBe("members");
    expect(chatSideColumn({ ...base, membersShown: true, dm: { group: true } })).toBeNull();
    expect(threadsColumn("s", "c").id).toBe("threads");
  });

  it("limits the member list to a restricted channel's people", () => {
    const conversation = { participants: [{ user_id: "ana" }] } as unknown as SpaceConversation;
    const column = chatSideColumn({
      spaceId: "s",
      conversationId: "c",
      space: space("s"),
      conversation,
      restricted: true,
      membersShown: true,
      search: { open: false, header: null, content: null },
      thread: null,
      pinnedOpen: false,
    });
    const visibleTo = (
      column?.content as { props: { visibleTo?: (member: { user_id: string }) => boolean } }
    ).props.visibleTo;
    expect(visibleTo?.({ user_id: "ana" })).toBe(true);
    expect(visibleTo?.({ user_id: "bo" })).toBe(false);
  });
});

describe("the home chat", () => {
  it("prefers the person's own Personal, then any Personal, then the first Space", () => {
    expect(homeChatSpace([])).toBeUndefined();
    expect(homeChatSpace([space("a"), space("p", { is_default: true })])?.id).toBe("p");
    expect(
      homeChatSpace([
        space("p", { is_default: true }),
        space("o", { is_default: true, role: "owner" }),
      ])?.id,
    ).toBe("o");
    expect(homeChatSpace([space("a"), space("b")])?.id).toBe("a");
  });

  it("opens the home chat or one of its conversations as a tab", () => {
    useSpacesStore.setState({ spaces: [space("home", { is_default: true, role: "owner" })] });
    const { result } = renderHook(() => useOpenSpaceChat(), { wrapper: MemoryRouter });
    result.current();
    expect(navigate).toHaveBeenLastCalledWith("/spaces/home/social/misty", { replace: true });
    result.current("c1");
    expect(navigate).toHaveBeenLastCalledWith("/spaces/home/social/misty?conversation=c1", {
      replace: true,
    });
  });

  it("does nothing with no Space or a route it can't open", () => {
    useSpacesStore.setState({ spaces: [] });
    const { result } = renderHook(() => useOpenSpaceChat(), { wrapper: MemoryRouter });
    result.current();
    useSpacesStore.setState({ spaces: [space("bad", { is_default: true })] });
    result.current();
    expect(navigate).not.toHaveBeenCalled();
  });
});

describe("Space chat access", () => {
  it("lets the owner and members write unless the Space is reference only", () => {
    useSpacesStore.setState({
      spaces: [space("s", { role: "owner" })],
      referenceOnly: false,
    } as never);
    const owner = renderHook(() => useSpaceChatAccess("s")).result.current;
    expect(owner).toMatchObject({ canWriteMessages: true, isOwner: true });
    useSpacesStore.setState({ referenceOnly: true } as never);
    const reference = renderHook(() => useSpaceChatAccess("x")).result.current;
    expect(reference).toMatchObject({
      canWriteMessages: false,
      isOwner: false,
      activeSpace: undefined,
    });
  });
});

describe("loading a Space's members", () => {
  it("shares one load between callers until it settles", async () => {
    let finish: () => void = () => {};
    const loadMembers = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    useSpacesStore.setState({ loadMembers } as never);
    const first = loadSpaceMembers("s");
    expect(loadSpaceMembers("s")).toBe(first);
    finish();
    await first;
    void loadSpaceMembers("s");
    expect(loadMembers).toHaveBeenCalledTimes(2);
  });
});
