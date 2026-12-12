import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMessageNotices } from "@/shared/lib/message_notices";

const mocks = vi.hoisted(() => ({
  user: { id: "me" } as { id: string } | null,
  invoke: vi.fn(async () => undefined),
  tauri: false,
  stores: {} as Record<string, { setState: (state: Record<string, unknown>) => void }>,
}));

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: mocks.user }) }));

vi.mock("@/features/agents", async () => {
  const { create } = await import("zustand");
  const threads = create(() => ({ channels: {} as Record<string, unknown> }));
  mocks.stores.threads = threads as never;
  return { useThreadStore: threads };
});

vi.mock("@/features/app-windows", async () => {
  const { create } = await import("zustand");
  const windows = create(() => ({ identity: { spaceId: "" as string } }));
  mocks.stores.windows = windows as never;
  return { useSpaceWindowStore: windows };
});

vi.mock("@/features/spaces", async () => {
  const { create } = await import("zustand");
  const spaces = create(() => ({
    spaces: [] as { id: string }[],
    invitations: [] as unknown[],
  }));
  mocks.stores.spaces = spaces as never;
  return { useSpacesStore: spaces };
});

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.tauri }));

const { AppBadgeSync, useAttentionCounts, useSpaceMentionCounting, useSpaceMentions } =
  await import("./attention");

const store = (name: string) => mocks.stores[name]!;

function message(spaceId: string, payload: Record<string, unknown>, type = "message.created") {
  window.dispatchEvent(
    new CustomEvent("misty:space-message-event", { detail: { spaceId, event: { type, payload } } }),
  );
}

beforeEach(() => {
  mocks.user = { id: "me" };
  mocks.tauri = false;
  mocks.invoke.mockClear();
  store("threads").setState({ channels: {} });
  store("windows").setState({ identity: { spaceId: "" } });
  store("spaces").setState({ spaces: [], invitations: [] });
  useSpaceMentions.setState({ bySpace: {} });
  useMessageNotices.setState({
    value: { spaces: "mentions", sound: true, badge: true, muted: [] },
  });
});
afterEach(cleanup);

describe("mentions in Spaces", () => {
  it("counts a message naming the person in a Space they aren't looking at", () => {
    store("spaces").setState({ spaces: [{ id: "team" }, { id: "home" }] });
    renderHook(() => useSpaceMentionCounting());
    act(() => {
      message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "ana", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "me", content: [{ user_id: "me" }] });
      message("team", { sender_user_id: "ana", content: [{ user_id: "bo" }] });
      message("team", { sender_user_id: "ana", content: "plain" });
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
  it("is quiet when nothing waits", () => {
    const { result } = renderHook(() => useAttentionCounts());
    expect(result.current).toMatchObject({ total: 0 });
  });
});

describe("the app's badge", () => {
  it("shows the total on the app icon, or nothing when badges are off", () => {
    mocks.tauri = true;
    store("spaces").setState({ spaces: [], invitations: [{}, {}, {}] });
    const { rerender } = renderHook(() => AppBadgeSync());
    expect(mocks.invoke).toHaveBeenLastCalledWith("app_set_badge", { count: 3 });
    act(() =>
      useMessageNotices.setState({
        value: { spaces: "mentions", sound: true, badge: false, muted: [] },
      }),
    );
    rerender();
    expect(mocks.invoke).toHaveBeenLastCalledWith("app_set_badge", { count: 0 });
  });

  it("leaves the badge alone outside the desktop app", () => {
    store("spaces").setState({ spaces: [], invitations: [{}] });
    renderHook(() => AppBadgeSync());
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
