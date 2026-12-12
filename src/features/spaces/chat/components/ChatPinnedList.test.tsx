import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  pinnedMessages: vi.fn(),
  pinMessage: vi.fn(),
  unpinMessage: vi.fn(),
  personAvatar: vi.fn(),
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatPinnedHeader, ChatPinnedList, usePinnedMessagesSync } from "./ChatPinnedList";
import { usePinTool } from "./pin_tool";
import { pinnedChatKey, useIsPinned, usePinnedStore } from "./pinned_store";

function message(id: string, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq: 1,
    space_id: "sp",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: `said ${id}` }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  } as SpaceMessage;
}

function setSpace(permissions: string[] = []) {
  useSpacesStore.setState({
    spaces: [
      {
        id: "sp",
        name: "Crew",
        role: "member",
        permissions,
        owner_user_id: "owner",
      } as unknown as Space,
    ],
    membersBySpace: {},
  });
}

function Where() {
  const location = useLocation();
  return <div data-testid="where">{location.pathname + location.search}</div>;
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.personAvatar.mockRejectedValue(new Error("none"));
  notices.notify.mockReset();
  usePinnedStore.setState({ byChat: {} });
  useChatSidePanel.getState().reset();
  setSpace();
});

afterEach(cleanup);

describe("the pinned store", () => {
  it("loads a chat's pins and shows them as done", async () => {
    api.pinnedMessages.mockResolvedValue([message("m1")]);
    await usePinnedStore.getState().load("sp", "c");
    expect(usePinnedStore.getState().byChat[pinnedChatKey("sp", "c")]).toEqual({
      status: "done",
      messages: [message("m1")],
    });
    expect(api.pinnedMessages).toHaveBeenCalledWith("sp", "c");
  });

  it("marks a first load that fails as failed, but keeps pins already shown", async () => {
    api.pinnedMessages.mockRejectedValueOnce(new Error("down"));
    await usePinnedStore.getState().load("sp", "c");
    expect(usePinnedStore.getState().byChat["sp:c"]).toEqual({ status: "failed" });

    api.pinnedMessages.mockResolvedValueOnce([message("m1")]);
    await usePinnedStore.getState().load("sp", "c");
    api.pinnedMessages.mockRejectedValueOnce(new Error("down"));
    await usePinnedStore.getState().load("sp", "c");
    expect(usePinnedStore.getState().byChat["sp:c"]).toEqual({
      status: "done",
      messages: [message("m1")],
    });
  });

  it("ensures a load only once per chat", async () => {
    api.pinnedMessages.mockResolvedValue([]);
    usePinnedStore.getState().ensure("sp", "c");
    usePinnedStore.getState().ensure("sp", "c");
    await waitFor(() => expect(usePinnedStore.getState().byChat["sp:c"]?.status).toBe("done"));
    expect(api.pinnedMessages).toHaveBeenCalledTimes(1);
  });

  it("pins a message at once and keeps it pinned when the server agrees", async () => {
    usePinnedStore.setState({ byChat: { "sp:c": { status: "done", messages: [message("old")] } } });
    api.pinMessage.mockResolvedValue(undefined);
    await usePinnedStore.getState().setPinned("sp", "c", message("new"), true);
    const list = usePinnedStore.getState().byChat["sp:c"];
    expect(list?.status === "done" && list.messages.map((item) => item.id)).toEqual(["new", "old"]);
    expect(api.pinMessage).toHaveBeenCalledWith("sp", "c", "new");
  });

  it("puts the list back and says so when unpinning fails", async () => {
    const before = { status: "done" as const, messages: [message("m1")] };
    usePinnedStore.setState({ byChat: { "sp:c": before } });
    api.unpinMessage.mockRejectedValue(new Error("no"));
    await usePinnedStore.getState().setPinned("sp", "c", message("m1"), false);
    expect(usePinnedStore.getState().byChat["sp:c"]).toBe(before);
    expect(notices.notify).toHaveBeenCalledWith({
      message: "Couldn’t unpin this message.",
      tone: "error",
    });
  });

  it("says so when pinning fails with no list loaded", async () => {
    api.pinMessage.mockRejectedValue(new Error("no"));
    await usePinnedStore.getState().setPinned("sp", "c", message("m1"), true);
    expect(usePinnedStore.getState().byChat["sp:c"]).toBeUndefined();
    expect(notices.notify).toHaveBeenCalledWith({
      message: "Couldn’t pin this message.",
      tone: "error",
    });
  });

  it("knows whether a message is pinned", () => {
    usePinnedStore.setState({ byChat: { "sp:c": { status: "done", messages: [message("m1")] } } });
    expect(renderHook(() => useIsPinned("sp", "c", "m1")).result.current).toBe(true);
    expect(renderHook(() => useIsPinned("sp", "c", "m2")).result.current).toBe(false);
  });
});

describe("the pin tool on a message", () => {
  it("offers Pin to someone who manages messages and toggles to Unpin once pinned", async () => {
    api.pinnedMessages.mockResolvedValue([]);
    api.pinMessage.mockResolvedValue(undefined);
    const target = message("m1");
    const { result } = renderHook(() => usePinTool("sp", target, true));
    await waitFor(() => expect(api.pinnedMessages).toHaveBeenCalledWith("sp", "c"));
    expect(result.current?.label).toBe("Pin message");
    act(() => result.current?.onSelect?.());
    await waitFor(() => expect(result.current?.label).toBe("Unpin message"));
    expect(api.pinMessage).toHaveBeenCalledWith("sp", "c", "m1");
  });

  it("offers nothing to a member who can't manage messages in a Space", () => {
    const { result } = renderHook(() => usePinTool("sp", message("m1"), false));
    expect(result.current).toBeNull();
    expect(api.pinnedMessages).not.toHaveBeenCalled();
  });

  it("lets anyone pin in a direct chat that isn't a listed Space", () => {
    api.pinnedMessages.mockResolvedValue([]);
    const { result } = renderHook(() => usePinTool("dm-space", message("m1"), false));
    expect(result.current?.label).toBe("Pin message");
  });

  it("offers nothing on a message still sending or on a thread reply", () => {
    api.pinnedMessages.mockResolvedValue([]);
    expect(
      renderHook(() => usePinTool("sp", message("m1", { local_delivery_state: "sending" }), true))
        .result.current,
    ).toBeNull();
    expect(
      renderHook(() => usePinTool("sp", message("m2", { thread_root_id: "root" }), true)).result
        .current,
    ).toBeNull();
  });
});

describe("the pinned messages panel", () => {
  function show() {
    return render(
      <MemoryRouter initialEntries={["/spaces/sp/chat?tab=1"]}>
        <ChatPinnedHeader spaceId="sp" conversationId="c" />
        <ChatPinnedList spaceId="sp" conversationId="c" />
        <Where />
      </MemoryRouter>,
    );
  }

  it("lists the pins with their count and jumps to one", async () => {
    setSpace(["messages.manage"]);
    api.pinnedMessages.mockResolvedValue([
      message("m1"),
      message("m2", { sender_agent_id: "bot", sender_kind: "agent", sender_name: "Scout" }),
    ]);
    show();
    expect(await screen.findByText("said m1")).toBeTruthy();
    expect(screen.getByText("Scout")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "Jump to message" })[0]!);
    expect(screen.getByTestId("where").textContent).toBe("/spaces/sp/chat?tab=1&message=m1");
  });

  it("unpins a message for someone allowed to", async () => {
    setSpace(["messages.manage"]);
    api.pinnedMessages.mockResolvedValue([message("m1")]);
    api.unpinMessage.mockResolvedValue(undefined);
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Unpin message" }));
    expect(api.unpinMessage).toHaveBeenCalledWith("sp", "c", "m1");
    expect(await screen.findByText("No pinned messages")).toBeTruthy();
  });

  it("hides Unpin from a member who can't manage messages", async () => {
    api.pinnedMessages.mockResolvedValue([message("m1")]);
    show();
    await screen.findByText("said m1");
    expect(screen.queryByRole("button", { name: "Unpin message" })).toBeNull();
  });

  it("offers Try again when the pins couldn't load", async () => {
    api.pinnedMessages.mockRejectedValueOnce(new Error("down"));
    show();
    const retry = await screen.findByRole("button", { name: "Try again" });
    api.pinnedMessages.mockResolvedValue([]);
    fireEvent.click(retry);
    expect(await screen.findByText("No pinned messages")).toBeTruthy();
  });

  it("closes from its header", () => {
    useChatSidePanel.getState().openPinned();
    api.pinnedMessages.mockResolvedValue([]);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Close pinned messages" }));
    expect(useChatSidePanel.getState().pinnedOpen).toBe(false);
  });

  it("reloads the pins when this chat's pins change elsewhere", async () => {
    api.pinnedMessages.mockResolvedValue([]);
    renderHook(() => usePinnedMessagesSync("sp", "c"));
    await waitFor(() => expect(api.pinnedMessages).toHaveBeenCalledTimes(1));
    const raise = (detail: unknown) =>
      window.dispatchEvent(new CustomEvent("misty:space-message-event", { detail }));
    raise({ spaceId: "other", conversationId: "c", event: { type: "message.pinned" } });
    raise({ spaceId: "sp", conversationId: "c", event: { type: "message.created" } });
    raise({ spaceId: "sp", conversationId: "d", event: { type: "message.pinned" } });
    expect(api.pinnedMessages).toHaveBeenCalledTimes(1);
    raise({ spaceId: "sp", conversationId: "c", event: { type: "message.unpinned" } });
    await waitFor(() => expect(api.pinnedMessages).toHaveBeenCalledTimes(2));
  });
});
