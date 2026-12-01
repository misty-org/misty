import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMessageNotices } from "@/shared/lib/message_notices";

const mocks = vi.hoisted(() => ({
  user: { id: "me" } as { id: string } | null,
  dms: [] as { id: string; unread_count?: number }[],
  friends: { incoming: [] as unknown[] } as { incoming: unknown[] } | undefined,
  statuses: {} as Record<string, string>,
  invoke: vi.fn(async () => undefined),
  tauri: false,
  stores: {} as Record<string, { setState: (state: Record<string, unknown>) => void }>,
}));

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: mocks.user }) }));

vi.mock("@/features/agents", async () => {
  const { create } = await import("zustand");
  const misty = create(() => ({ conversations: [] as unknown[] }));
  const agents = create(() => ({ agents: [] as unknown[] }));
  const lessons = create(() => ({ lessons: {} as Record<string, unknown> }));
  mocks.stores.misty = misty as never;
  mocks.stores.agents = agents as never;
  mocks.stores.lessons = lessons as never;
  return {
    homeSpaceOf: (_account: string, agent: { home?: string }) => agent.home,
    isChatUnread: (chat: { markedUnread?: boolean }) => Boolean(chat.markedUnread),
    useAgentAccountId: () => "me",
    useChatStatuses: () => mocks.statuses,
    useLessonStore: lessons,
    useMistyStore: misty,
    usePersonalAgentsStore: agents,
  };
});

vi.mock("@/features/app-windows", async () => {
  const { create } = await import("zustand");
  const windows = create(() => ({
    identity: { spaceId: "" as string },
    personalSpaceId: "personal",
  }));
  mocks.stores.windows = windows as never;
  return { useSpaceWindowStore: windows };
});

vi.mock("@/features/direct", () => ({
  useDms: () => ({ data: mocks.dms }),
  useFriends: () => ({ data: mocks.friends }),
}));

vi.mock("@/features/spaces", async () => {
  const { create } = await import("zustand");
  const spaces = create(() => ({
    spaces: [] as { id: string; is_default?: boolean }[],
    invitations: [] as unknown[],
  }));
  mocks.stores.spaces = spaces as never;
  return { useSpacesStore: spaces };
});

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.tauri }));

const {
  AppBadgeSync,
  attentionByAgent,
  useAttentionCounts,
  useSpaceMentionCounting,
  useSpaceMentions,
} = await import("./attention");

const store = (name: string) => mocks.stores[name]!;

function chat(id: string, agentId: string, extra: Record<string, unknown> = {}) {
  return { id, agentId, updatedAt: "2026-11-30T10:00:00Z", messages: [{}], ...extra };
}

function message(spaceId: string, payload: Record<string, unknown>, type = "message.created") {
  window.dispatchEvent(
    new CustomEvent("misty:space-message-event", { detail: { spaceId, event: { type, payload } } }),
  );
}

beforeEach(() => {
  mocks.user = { id: "me" };
  mocks.dms = [];
  mocks.friends = { incoming: [] };
  mocks.statuses = {};
  mocks.tauri = false;
  mocks.invoke.mockClear();
  store("misty").setState({ conversations: [] });
  store("agents").setState({ agents: [] });
  store("lessons").setState({ lessons: {} });
  store("windows").setState({ identity: { spaceId: "" }, personalSpaceId: "personal" });
  store("spaces").setState({ spaces: [], invitations: [] });
  useSpaceMentions.setState({ bySpace: {} });
  useMessageNotices.setState({
    value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: [] },
  });
});
afterEach(cleanup);

describe("attentionByAgent", () => {
  it("counts each agent's unread and waiting chats, skipping archived and agentless ones", () => {
    const counts = attentionByAgent(
      [
        chat("a", "scout", { markedUnread: true }),
        chat("b", "scout"),
        chat("c", "scout", { markedUnread: true, archivedAt: "x" }),
        chat("d", "", { markedUnread: true }),
        chat("e", "quill"),
      ] as never,
      { b: "needs-you", e: "working" } as never,
    );
    expect(counts.get("scout")).toEqual({ count: 2, waiting: true });
    expect(counts.has("quill")).toBe(false);
  });
});

describe("mentions in shared Spaces", () => {
  it("counts a message naming the person in a Space they aren't looking at", () => {
    store("spaces").setState({ spaces: [{ id: "team" }, { id: "home", is_default: true }] });
    renderHook(() => useSpaceMentionCounting());
    act(() => {
      message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "me", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "ana", content: [{ user_id: "bo" }] });
      message("team", { sender_user_id: "ana", content: "plain" });
      message("home", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("gone", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] }, "message.edited");
    });
    expect(useSpaceMentions.getState().bySpace).toEqual({ team: 2 });
  });

  it("ignores mentions in the Space the window shows and clears them when it opens", () => {
    store("spaces").setState({ spaces: [{ id: "team" }, { id: "other" }] });
    useSpaceMentions.setState({ bySpace: { team: 3, other: 1 } });
    renderHook(() => useSpaceMentionCounting());
    act(() => store("windows").setState({ identity: { spaceId: "team" } }));
    expect(useSpaceMentions.getState().bySpace).toEqual({ other: 1 });
    act(() => message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] }));
    expect(useSpaceMentions.getState().bySpace).toEqual({ other: 1 });
  });

  it("counts nothing while signed out", () => {
    mocks.user = null;
    store("spaces").setState({ spaces: [{ id: "team" }] });
    renderHook(() => useSpaceMentionCounting());
    act(() => message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] }));
    expect(useSpaceMentions.getState().bySpace).toEqual({});
  });
});

describe("useAttentionCounts", () => {
  it("adds unread DMs, friend requests, agents' threads, mentions and invitations", () => {
    mocks.dms = [{ id: "dm1", unread_count: 2 }, { id: "dm2", unread_count: 5 }, { id: "dm3" }];
    useMessageNotices.setState({
      value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: ["dm2"] },
    });
    mocks.friends = { incoming: [{}, {}] };
    store("spaces").setState({ spaces: [], invitations: [{}] });
    useSpaceMentions.setState({ bySpace: { team: 4 } });
    store("agents").setState({
      agents: [
        { id: "scout", enabled: true },
        { id: "quill", enabled: true, home: "team" },
        { id: "off", enabled: false, home: "team" },
        { id: "sys", enabled: true, system_managed: true },
      ],
    });
    store("misty").setState({
      conversations: [
        chat("c1", "scout", { markedUnread: true }),
        chat("c2", "quill"),
        chat("c3", "off", { markedUnread: true }),
        chat("c4", "sys", { markedUnread: true }),
        chat("c5", "scout", { markedUnread: true, place: "x" }),
        chat("c6", "scout", { markedUnread: true, messages: [] }),
      ],
    });
    mocks.statuses = { c2: "needs-you" };
    const { result } = renderHook(() => useAttentionCounts());
    expect(result.current.personal).toEqual({ count: 2, state: "results" });
    expect(result.current.friendRequests).toBe(2);
    expect(result.current.bySpace.get("team")).toEqual({ count: 4, state: "waiting" });
    expect(result.current.total).toBe(2 + 2 + 1 + 1 + 4 + 1);
  });

  it("is quiet when nothing waits", () => {
    mocks.friends = undefined;
    const { result } = renderHook(() => useAttentionCounts());
    expect(result.current).toMatchObject({
      personal: { count: 0, state: undefined },
      friendRequests: 0,
      total: 0,
    });
  });
});

describe("the app's badge", () => {
  it("shows the total on the app icon, or nothing when badges are off", () => {
    mocks.tauri = true;
    mocks.friends = { incoming: [{}, {}, {}] };
    const { rerender } = renderHook(() => AppBadgeSync());
    expect(mocks.invoke).toHaveBeenLastCalledWith("app_set_badge", { count: 3 });
    act(() =>
      useMessageNotices.setState({
        value: { direct: true, spaces: "mentions", sound: true, badge: false, muted: [] },
      }),
    );
    rerender();
    expect(mocks.invoke).toHaveBeenLastCalledWith("app_set_badge", { count: 0 });
  });

  it("leaves the badge alone outside the desktop app", () => {
    mocks.friends = { incoming: [{}] };
    renderHook(() => AppBadgeSync());
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
