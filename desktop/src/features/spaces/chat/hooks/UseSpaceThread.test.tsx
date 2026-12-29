import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { configureAPISession } from "@/api/client/session";
import type { SpaceEvent, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { spacesResyncEvent } from "@/features/spaces/list/spaces_resync";
import { useSpaceThread } from "./use_space_thread";

const api = vi.hoisted(() => ({
  threadReplies: vi.fn(),
  markThreadRead: vi.fn(async () => undefined),
  sendConversationMessage: vi.fn(),
  sendMessage: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

function reply(id: string, seq: number, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq,
    space_id: "s",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: id }],
    artifacts: [],
    reactions: [],
    thread_root_id: "root",
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  };
}

function raise(event: Partial<SpaceEvent> & { type: string; payload: Record<string, unknown> }) {
  window.dispatchEvent(
    new CustomEvent("misty:space-message-event", {
      detail: {
        spaceId: "s",
        event: { id: 1, space_id: "s", created_at: "2026-11-30T10:00:00Z", ...event },
      },
    }),
  );
}

const baseOptions = {
  spaceId: "s",
  conversationId: "c",
  rootId: "root",
  currentUser: { id: "me", name: "Me" },
  members: [],
};

let focused = true;
let session = 0;

beforeEach(() => {
  focused = true;
  session += 1;
  const generation = session;
  configureAPISession({
    isTransitioning: () => false,
    readGeneration: () => generation,
    readToken: async () => "",
  });
  vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
  Object.values(api).forEach((mock) => mock.mockReset());
  api.markThreadRead.mockResolvedValue(undefined);
});

afterEach(cleanup);

describe("a thread's replies", () => {
  it("loads the replies, marks the thread read and says whether older ones exist", async () => {
    api.threadReplies.mockResolvedValue({
      messages: [reply("r2", 2), reply("r1", 1)],
      has_older: true,
    });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    expect(result.current.loading).toBe(true);
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.replies.map((m) => m.id)).toEqual(["r1", "r2"]);
    expect(result.current.hasOlder).toBe(true);
    expect(api.markThreadRead).toHaveBeenCalledWith("s", "root");
  });

  it("shows nothing and loads nothing without a root", async () => {
    const { result } = renderHook(() => useSpaceThread({ ...baseOptions, rootId: "" }));
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.replies).toEqual([]);
    expect(api.threadReplies).not.toHaveBeenCalled();
  });

  it("shows the server's reason when the thread can't load", async () => {
    api.threadReplies.mockRejectedValue(new Error("Gone"));
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.error).toBe("Gone"));
    expect(result.current.loading).toBe(false);
  });

  it("falls back to a plain reason for an odd failure", async () => {
    api.threadReplies.mockRejectedValue("nope");
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.error).toBe("This thread could not be loaded."));
  });

  it("waits to mark read until the window is looked at again", async () => {
    focused = false;
    api.threadReplies.mockResolvedValue({ messages: [reply("r1", 1)], has_older: false });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(api.markThreadRead).not.toHaveBeenCalled();
    focused = true;
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(api.markThreadRead).toHaveBeenCalledTimes(1);
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(api.markThreadRead).toHaveBeenCalledTimes(1);
  });

  it("keeps a background Team thread unread until its tab is shown, without reloading it", async () => {
    api.threadReplies.mockResolvedValue({ messages: [reply("r1", 1)], has_older: false });
    const { result, rerender } = renderHook(
      (viewShown: boolean) => useSpaceThread({ ...baseOptions, viewShown }),
      { initialProps: false },
    );
    await waitFor(() => expect(result.current.loading).toBe(false));
    act(() => {
      window.dispatchEvent(new Event("focus"));
      raise({ type: "message.created", payload: { ...reply("r2", 2) } });
    });
    expect(api.markThreadRead).not.toHaveBeenCalled();
    expect(result.current.replies).toHaveLength(2);
    rerender(true);
    expect(api.markThreadRead).toHaveBeenCalledExactlyOnceWith("s", "root");
    expect(api.threadReplies).toHaveBeenCalledTimes(1);
  });

  it("takes in replies, edits, reactions and deletes as they arrive", async () => {
    api.threadReplies.mockResolvedValue({ messages: [reply("r1", 1)], has_older: false });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    api.markThreadRead.mockClear();

    act(() => raise({ type: "message.created", payload: { ...reply("r2", 2) } }));
    expect(result.current.replies.map((m) => m.id)).toEqual(["r1", "r2"]);
    expect(api.markThreadRead).toHaveBeenCalledTimes(1);

    act(() =>
      raise({
        type: "message.created",
        payload: { ...reply("x", 3, { thread_root_id: "other" }) },
      }),
    );
    expect(result.current.replies.map((m) => m.id)).toEqual(["r1", "r2"]);

    act(() =>
      raise({
        type: "message.updated",
        payload: {
          message_id: "r1",
          content: [{ type: "text", text: "edited" }],
          edited_at: "later",
        },
      }),
    );
    expect(result.current.replies[0].content).toEqual([{ type: "text", text: "edited" }]);
    expect(result.current.replies[0].edited_at).toBe("later");

    act(() =>
      raise({
        type: "message.reaction_added",
        actor_user_id: "me",
        payload: { message_id: "r2", emoji: "👍", reactions: [{ emoji: "👍", count: 1 }] },
      }),
    );
    expect(result.current.replies[1].reactions).toEqual([
      { emoji: "👍", count: 1, reacted_by_me: true },
    ]);

    act(() => raise({ type: "message.weird", payload: {} }));
    expect(result.current.replies).toHaveLength(2);

    act(() => raise({ type: "message.deleted", payload: { message_id: "r1" } }));
    expect(result.current.replies.map((m) => m.id)).toEqual(["r2"]);
  });

  it("ignores events from another Space", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    act(() => {
      window.dispatchEvent(
        new CustomEvent("misty:space-message-event", {
          detail: { spaceId: "other", event: { type: "message.created", payload: reply("r9", 9) } },
        }),
      );
    });
    expect(result.current.replies).toEqual([]);
  });

  it("loads again after a resync", async () => {
    api.threadReplies.mockResolvedValue({ messages: [reply("r1", 1)], has_older: false });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    api.threadReplies.mockResolvedValue({
      messages: [reply("r1", 1), reply("r2", 2)],
      has_older: false,
    });
    act(() => {
      window.dispatchEvent(new Event(spacesResyncEvent));
    });
    await waitFor(() => expect(result.current.replies).toHaveLength(2));
  });
});

describe("older replies", () => {
  it("loads the page before the oldest reply", async () => {
    api.threadReplies.mockResolvedValueOnce({ messages: [reply("r5", 5)], has_older: true });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.hasOlder).toBe(true));
    api.threadReplies.mockResolvedValueOnce({ messages: [reply("r4", 4)], has_older: false });
    let loaded = false;
    await act(async () => {
      loaded = await result.current.loadOlder();
    });
    expect(loaded).toBe(true);
    expect(api.threadReplies).toHaveBeenLastCalledWith("s", "root", 5);
    expect(result.current.replies.map((m) => m.id)).toEqual(["r4", "r5"]);
    expect(result.current.hasOlder).toBe(false);
    expect(result.current.loadingOlder).toBe(false);
  });

  it("does nothing when there is nothing older", async () => {
    api.threadReplies.mockResolvedValueOnce({ messages: [reply("r5", 5)], has_older: false });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    let loaded = true;
    await act(async () => {
      loaded = await result.current.loadOlder();
    });
    expect(loaded).toBe(false);
    expect(api.threadReplies).toHaveBeenCalledTimes(1);
  });

  it("says why older replies failed", async () => {
    api.threadReplies.mockResolvedValueOnce({ messages: [reply("r5", 5)], has_older: true });
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.hasOlder).toBe(true));
    api.threadReplies.mockRejectedValueOnce("bad");
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(result.current.error).toBe("Older replies could not be loaded.");
    api.threadReplies.mockRejectedValueOnce(new Error("Offline"));
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(result.current.error).toBe("Offline");
  });
});

describe("sending a reply", () => {
  it.each(["sent", "failed"])(
    "keeps a late %s reply on the original thread after switching Spaces",
    async (status) => {
      api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
      let settle: () => void = () => {};
      api.sendConversationMessage.mockImplementation(
        () =>
          new Promise((resolve, reject) => {
            settle = () =>
              status === "sent"
                ? resolve({ message: reply("saved", 10, { sender_user_id: "me" }) })
                : reject(new Error("Offline"));
          }),
      );
      const { result, rerender } = renderHook((options) => useSpaceThread(options), {
        initialProps: baseOptions,
      });
      await waitFor(() => expect(result.current.loading).toBe(false));
      let delivery: Promise<void> = Promise.resolve();
      act(() => {
        delivery = result.current.send("private");
      });
      await waitFor(() => expect(api.sendConversationMessage).toHaveBeenCalledOnce());
      const pending = result.current.replies[0];
      rerender({ ...baseOptions, spaceId: "another", conversationId: "another" });
      await waitFor(() => expect(result.current.loading).toBe(false));
      await act(async () => {
        settle();
        await delivery;
        await result.current.retry({ ...pending, local_delivery_state: "failed" });
      });
      expect(result.current.replies).toEqual([]);
      expect(result.current.error).toBe("");
      expect(api.sendConversationMessage).toHaveBeenCalledOnce();
      rerender(baseOptions);
      await waitFor(() => expect(result.current.replies).toHaveLength(1));
      expect(result.current.replies[0].client_nonce).toBe(pending.client_nonce);
      if (status === "sent") expect(result.current.replies[0].id).toBe("saved");
      else expect(result.current.replies[0].local_delivery_state).toBe("failed");
    },
  );

  it("shows it at once and swaps in the saved reply", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    let answer: (value: { message: SpaceMessage }) => void = () => {};
    api.sendConversationMessage.mockImplementation(
      () => new Promise((resolve) => (answer = resolve)),
    );
    const afterSend = vi.fn();
    const { result } = renderHook(() => useSpaceThread({ ...baseOptions, afterSend }));
    await waitFor(() => expect(result.current.loading).toBe(false));

    let sent: Promise<void> = Promise.resolve();
    act(() => {
      sent = result.current.send("  hello  ");
    });
    await waitFor(() => expect(result.current.replies).toHaveLength(1));
    expect(result.current.replies[0].local_delivery_state).toBe("sending");
    expect(result.current.replies[0].content).toEqual([{ type: "text", text: "hello" }]);
    await waitFor(() => expect(api.sendConversationMessage).toHaveBeenCalled());
    const call = api.sendConversationMessage.mock.calls[0];
    expect(call.slice(0, 3)).toEqual(["s", "c", [{ type: "text", text: "hello" }]]);
    expect(call[8]).toBe("root");
    expect(afterSend).not.toHaveBeenCalled();
    await act(async () => {
      answer({ message: reply("saved", 10, { client_nonce: "", sender_user_id: "me" }) });
      await sent;
    });
    expect(result.current.replies.map((m) => m.id)).toEqual(["saved"]);
    expect(afterSend).toHaveBeenCalledWith(expect.objectContaining({ id: "saved" }));
  });

  it("sends to the Space's chat when there is no conversation", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    api.sendMessage.mockResolvedValue({ message: reply("saved", 3) });
    const { result } = renderHook(() => useSpaceThread({ ...baseOptions, conversationId: "" }));
    await waitFor(() => expect(result.current.loading).toBe(false));
    await act(async () => {
      await result.current.send("hi");
    });
    expect(api.sendMessage).toHaveBeenCalled();
    expect(api.sendMessage.mock.calls[0][6]).toBe("root");
  });

  it("sends nothing blank or while signed out", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    const { result, rerender } = renderHook((props) => useSpaceThread(props), {
      initialProps: baseOptions as Parameters<typeof useSpaceThread>[0],
    });
    await waitFor(() => expect(result.current.loading).toBe(false));
    await act(async () => {
      await result.current.send("   ");
    });
    rerender({ ...baseOptions, currentUser: undefined });
    await act(async () => {
      await result.current.send("hi");
    });
    expect(api.sendConversationMessage).not.toHaveBeenCalled();
  });

  it("marks a reply failed with the reason, and retry sends it again", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    api.sendConversationMessage.mockRejectedValueOnce(new Error("Too long"));
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    await act(async () => {
      await result.current.send("hi");
    });
    expect(result.current.error).toBe("Too long");
    const failed = result.current.replies[0];
    expect(failed.local_delivery_state).toBe("failed");

    await act(async () => {
      await result.current.retry({ ...failed, sender_user_id: "someone" });
    });
    expect(api.sendConversationMessage).toHaveBeenCalledTimes(1);

    api.sendConversationMessage.mockResolvedValueOnce({
      message: reply("saved", 4, { client_nonce: failed.client_nonce }),
    });
    await act(async () => {
      await result.current.retry(failed);
    });
    expect(api.sendConversationMessage).toHaveBeenCalledTimes(2);
    expect(api.sendConversationMessage.mock.calls[1][6]).toBe(failed.client_nonce);
    expect(result.current.replies.map((m) => m.id)).toEqual(["saved"]);
    expect(result.current.error).toBe("");
  });

  it("gives a plain reason for an odd send failure", async () => {
    api.threadReplies.mockResolvedValue({ messages: [], has_older: false });
    api.sendConversationMessage.mockRejectedValueOnce(42);
    const { result } = renderHook(() => useSpaceThread(baseOptions));
    await waitFor(() => expect(result.current.loading).toBe(false));
    await act(async () => {
      await result.current.send("hi");
    });
    expect(result.current.error).toBe("The reply could not be sent.");
  });
});
