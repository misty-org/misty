import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { clearMemberAgents, useMemberAgents } from "@/features/spaces/list/member_agents";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spaces_resync";
import { useAgentsInChannel } from "./use_agents_in_channel";
import { useChatReadReceipts } from "./use_chat_read_receipts";
import { useThreadsUnread } from "./use_threads_unread";
import { isChatOnScreen, isWindowViewing, showChat, useWindowViewing } from "./window_viewing";

const api = vi.hoisted(() => ({
  threads: vi.fn(),
  markConversationRead: vi.fn(),
  conversations: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

let focused = true;

beforeEach(() => {
  focused = true;
  vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
  Object.values(api).forEach((mock) => mock.mockReset());
  api.conversations.mockResolvedValue({ conversations: [] });
});

afterEach(cleanup);

function message(seq: number, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id: `m${seq}`,
    seq,
    space_id: "s",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [],
    created_at: "now",
    ...extra,
  } as SpaceMessage;
}

describe("whether the person is looking", () => {
  it("follows focus and visibility", () => {
    const { result } = renderHook(() => useWindowViewing());
    expect(result.current).toBe(true);
    focused = false;
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(result.current).toBe(false);
    expect(isWindowViewing()).toBe(false);
  });

  it("counts a chat on screen while any view of it shows", () => {
    expect(isChatOnScreen("s", "")).toBe(false);
    const hideOne = showChat("s", "");
    const hideTwo = showChat("s", "");
    expect(isChatOnScreen("s", "")).toBe(true);
    hideOne();
    expect(isChatOnScreen("s", "")).toBe(true);
    hideTwo();
    expect(isChatOnScreen("s", "")).toBe(false);
    focused = false;
    const hide = showChat("s", "c");
    expect(isChatOnScreen("s", "c")).toBe(false);
    hide();
  });
});

describe("read receipts", () => {
  it("marks a conversation read up to its newest sent message, once", async () => {
    api.markConversationRead.mockResolvedValue(undefined);
    const markSpaceRead = vi.fn(async () => undefined);
    const messages = [message(1), message(2), message(3, { local_delivery_state: "sending" })];
    const { rerender } = renderHook(
      (list: SpaceMessage[]) =>
        useChatReadReceipts({
          spaceId: "s",
          conversationId: "c",
          enabled: true,
          messages: list,
          markSpaceRead,
        }),
      { initialProps: messages },
    );
    await waitFor(() => expect(api.markConversationRead).toHaveBeenCalledWith("s", "c", 2));
    rerender([...messages]);
    expect(api.markConversationRead).toHaveBeenCalledTimes(1);
    expect(isChatOnScreen("s", "c")).toBe(true);
  });

  it("marks the Space chat through the store and tries again after a failure", async () => {
    const markSpaceRead = vi
      .fn()
      .mockRejectedValueOnce(new Error("x"))
      .mockResolvedValue(undefined);
    const { rerender } = renderHook(
      (list: SpaceMessage[]) =>
        useChatReadReceipts({
          spaceId: "s",
          conversationId: "",
          enabled: true,
          messages: list,
          markSpaceRead,
        }),
      { initialProps: [message(4)] },
    );
    await waitFor(() => expect(markSpaceRead).toHaveBeenCalledWith("s", 4));
    await Promise.resolve();
    rerender([message(4)]);
    await waitFor(() => expect(markSpaceRead).toHaveBeenCalledTimes(2));
  });

  it("marks nothing while disabled, unseen or empty", () => {
    const markSpaceRead = vi.fn(async () => undefined);
    renderHook(() =>
      useChatReadReceipts({
        spaceId: "s",
        conversationId: "",
        enabled: false,
        messages: [message(1)],
        markSpaceRead,
      }),
    );
    renderHook(() =>
      useChatReadReceipts({
        spaceId: "s",
        conversationId: "",
        enabled: true,
        messages: [],
        markSpaceRead,
      }),
    );
    focused = false;
    renderHook(() =>
      useChatReadReceipts({
        spaceId: "s",
        conversationId: "x",
        enabled: true,
        messages: [message(1)],
        markSpaceRead,
      }),
    );
    expect(markSpaceRead).not.toHaveBeenCalled();
    expect(api.markConversationRead).not.toHaveBeenCalled();
  });
});

describe("unread threads", () => {
  function raise(name: string, detail: unknown) {
    act(() => {
      window.dispatchEvent(new CustomEvent(name, { detail }));
    });
  }

  it("adds up this chat's unread thread replies and reloads on thread events", async () => {
    api.threads.mockResolvedValue({
      threads: [
        { root: { conversation_id: "c" }, unread_count: 2 },
        { root: { conversation_id: "c" }, unread_count: -1 },
        { root: { conversation_id: "other" }, unread_count: 5 },
      ],
    });
    const { result } = renderHook(() => useThreadsUnread("s", "c"));
    await waitFor(() => expect(result.current).toBe(2));
    expect(api.threads).toHaveBeenCalledTimes(1);

    raise("misty:space-message-event", {
      spaceId: "other",
      event: { type: "message.created", payload: { thread_root_id: "r" } },
    });
    raise("misty:space-message-event", {
      spaceId: "s",
      event: { type: "message.created", payload: {} },
    });
    raise(spaceReadEvent, { spaceId: "s", event: { type: "read.updated", payload: {} } });
    raise("misty:space-message-event", {
      spaceId: "s",
      event: { type: "message.updated", payload: {} },
    });
    expect(api.threads).toHaveBeenCalledTimes(1);

    raise("misty:space-message-event", {
      spaceId: "s",
      event: { type: "message.created", payload: { thread_root_id: "r" } },
    });
    raise(spaceReadEvent, {
      spaceId: "s",
      event: { type: "read.updated", payload: { thread_root_id: "r" } },
    });
    raise("misty:space-message-event", {
      spaceId: "s",
      event: { type: "message.deleted", payload: {} },
    });
    act(() => {
      window.dispatchEvent(new Event(spacesResyncEvent));
    });
    await waitFor(() => expect(api.threads).toHaveBeenCalledTimes(5));
  });

  it("stays at zero when threads can't load", async () => {
    api.threads.mockRejectedValue(new Error("x"));
    const { result } = renderHook(() => useThreadsUnread("s", ""));
    await waitFor(() => expect(api.threads).toHaveBeenCalled());
    expect(result.current).toBe(0);
  });
});

describe("agents in a channel", () => {
  afterEach(clearMemberAgents);

  it("shows only agents asked here, talking apart from working, and none resting", () => {
    useMemberAgents.getState().receive("s", "ana", [
      { id: "a1", name: "Scout", state: "working", doing: "thinking" },
      { id: "a2", name: "", state: "working", doing: "browser" },
      { id: "a3", name: "Idle", state: "resting", doing: "" },
      { id: "a4", name: "Stranger", state: "working", doing: "" },
      { id: "a5", name: "Writer", state: "working", doing: "", files: ["a.md"] },
    ]);
    const messages = [
      message(1, { sender_kind: "agent", sender_agent_id: "a1", sender_name: "Scout" }),
      message(2, {
        content: [
          { type: "mention", agent_id: "a2", label: "@Finder" },
          { type: "mention", agent_id: "a3", label: "Idle" },
          { type: "mention", agent_id: "a5", label: "Writer" },
        ],
      } as Partial<SpaceMessage>),
      message(3, { sender_user_id: "" }),
    ];
    const { result } = renderHook(() => useAgentsInChannel("s", messages));
    expect(result.current.typing.map((agent) => agent.name)).toEqual(["Scout"]);
    expect(result.current.working.map((agent) => agent.name)).toEqual(["Finder", "Writer"]);
  });
});
