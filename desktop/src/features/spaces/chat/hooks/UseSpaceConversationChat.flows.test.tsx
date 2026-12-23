import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceEvent, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { configureAPISession } from "@/api/client/session";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";
import { spacesResyncEvent } from "@/features/spaces/list/spaces_resync";
import { useSpaceConversationChat } from "./use_space_conversation_chat";

const api = vi.hoisted(() => ({ conversations: vi.fn(), conversationMessages: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

function message(seq: number, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id: `m${seq}`,
    seq,
    space_id: "s",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: `m${seq}` }],
    artifacts: [],
    reactions: [],
    created_at: `t${seq}`,
    ...extra,
  };
}

function newestFirst(from: number, to: number) {
  const list: SpaceMessage[] = [];
  for (let seq = to; seq >= from; seq -= 1) list.push(message(seq));
  return list;
}

function raise(event: Partial<SpaceEvent> | undefined, conversationId = "c") {
  act(() => {
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", {
        detail: {
          spaceId: "s",
          conversationId,
          event: event
            ? { id: 1, space_id: "s", created_at: "now", payload: {}, ...event }
            : undefined,
        },
      }),
    );
  });
}

let run = 0;

beforeEach(() => {
  forgetSpaceResources();
  run += 1;
  const generation = run;
  configureAPISession({
    isTransitioning: () => false,
    readGeneration: () => generation,
    readToken: async () => "",
  });
  api.conversations.mockReset().mockResolvedValue({ conversations: [{ id: "c" }] });
  api.conversationMessages.mockReset();
});

afterEach(cleanup);

function chat(conversationId = "c", spaceId = "s") {
  return renderHook(
    (props: { spaceId: string; conversationId: string }) =>
      useSpaceConversationChat(props.spaceId, props.conversationId),
    { initialProps: { spaceId, conversationId } },
  );
}

describe("a conversation's messages", () => {
  it("shows the saved copy first, then the newest page", async () => {
    let finish: (value: { messages: SpaceMessage[] }) => void = () => {};
    api.conversationMessages.mockImplementation(
      (
        _s: string,
        _c: string,
        _before: number,
        onCached?: (value: { messages: SpaceMessage[] }) => void,
      ) =>
        new Promise((resolve) => {
          onCached?.({ messages: [message(2), message(1)] });
          finish = resolve;
        }),
    );
    const { result } = chat();
    await waitFor(() => expect(result.current.messages.map((m) => m.id)).toEqual(["m1", "m2"]));
    expect(result.current.loadedConversationId).toBe("c");
    await act(async () => finish({ messages: newestFirst(1, 3) }));
    expect(result.current.messages.map((m) => m.id)).toEqual(["m1", "m2", "m3"]);
    expect(result.current.history).toBe("complete");
    await waitFor(() => expect(result.current.conversations).toEqual([{ id: "c" }]));
  });

  it("says why the conversation couldn't load", async () => {
    api.conversationMessages.mockRejectedValue("nope");
    const { result } = chat();
    await waitFor(() => expect(result.current.error).toBe("This group chat could not be loaded."));
    expect(result.current.loading).toBe(false);
  });

  it("shows nothing to load for the Space chat", async () => {
    const { result } = chat("");
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(api.conversationMessages).not.toHaveBeenCalled();
    expect(result.current.conversationsPending).toBe(false);
    expect(result.current.conversations).toEqual([]);
  });

  it("names a failed conversation list as the chat's error", async () => {
    api.conversations.mockRejectedValue(new Error("Forbidden"));
    api.conversationMessages.mockResolvedValue({ messages: [] });
    const { result } = chat();
    await waitFor(() => expect(result.current.error).toBe("Forbidden"));
    api.conversations.mockRejectedValue("x");
    forgetSpaceResources();
    const other = chat("c", `other-${run}`);
    await waitFor(() =>
      expect(other.result.current.error).toBe("This group chat could not be loaded."),
    );
  });
});

describe("live changes", () => {
  async function loaded() {
    api.conversationMessages.mockResolvedValue({ messages: newestFirst(1, 3) });
    const hook = chat();
    await waitFor(() => expect(hook.result.current.messages).toHaveLength(3));
    api.conversationMessages.mockClear();
    return hook;
  }

  it("counts thread replies on their root and takes them back when deleted", async () => {
    const { result } = await loaded();
    raise({ type: "message.created", payload: { ...message(9, { thread_root_id: "m1" }) } });
    expect(result.current.messages[0].reply_count).toBe(1);
    raise({ type: "message.updated", payload: { ...message(9, { thread_root_id: "m1" }) } });
    expect(result.current.messages[0].reply_count).toBe(1);
    raise({ type: "message.deleted", payload: { message_id: "m9", thread_root_id: "m1" } });
    expect(result.current.messages[0].reply_count).toBe(0);
    raise({ type: "message.deleted", payload: { message_id: "m3" } });
    expect(result.current.messages.map((m) => m.id)).toEqual(["m1", "m2"]);
    expect(api.conversationMessages).not.toHaveBeenCalled();
  });

  it("patches reactions in place and ignores other conversations", async () => {
    const { result } = await loaded();
    raise(
      {
        type: "message.reaction_added",
        payload: { message_id: "m2", emoji: "👍", reactions: [{ emoji: "👍", count: 1 }] },
      },
      "other",
    );
    raise({
      type: "message.reaction_added",
      payload: { message_id: "m2", emoji: "👍", reactions: [{ emoji: "👍", count: 1 }] },
    });
    expect(result.current.messages[1].reactions).toEqual([
      { emoji: "👍", count: 1, reacted_by_me: false },
    ]);
    expect(api.conversationMessages).not.toHaveBeenCalled();
  });

  it("fetches the newest page for anything else, and on a resync", async () => {
    const { result } = await loaded();
    api.conversationMessages.mockResolvedValue({ messages: newestFirst(2, 4) });
    raise({ type: "conversation.updated" });
    await waitFor(() =>
      expect(result.current.messages.map((m) => m.id)).toEqual(["m1", "m2", "m3", "m4"]),
    );
    api.conversationMessages.mockRejectedValue(new Error("Offline"));
    act(() => {
      window.dispatchEvent(new Event(spacesResyncEvent));
    });
    await waitFor(() => expect(result.current.error).toBe("Offline"));
    api.conversationMessages.mockRejectedValue("x");
    raise(undefined);
    await waitFor(() => expect(result.current.error).toBe("This group chat could not be loaded."));
  });
});

describe("older messages", () => {
  it("loads the page before the oldest message until the history is complete", async () => {
    api.conversationMessages.mockResolvedValueOnce({ messages: newestFirst(51, 100) });
    const { result } = chat();
    await waitFor(() => expect(result.current.messages).toHaveLength(50));
    expect(result.current.history).toBe("more");
    api.conversationMessages.mockResolvedValueOnce({ messages: newestFirst(41, 50) });
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(api.conversationMessages).toHaveBeenLastCalledWith("s", "c", 51);
    expect(result.current.messages).toHaveLength(60);
    expect(result.current.history).toBe("complete");
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(api.conversationMessages).toHaveBeenCalledTimes(2);
  });

  it("stays ready for more after a failure or when the oldest message went away", async () => {
    api.conversationMessages.mockResolvedValueOnce({ messages: newestFirst(51, 100) });
    const { result } = chat();
    await waitFor(() => expect(result.current.messages).toHaveLength(50));
    api.conversationMessages.mockRejectedValueOnce(new Error("x"));
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(result.current.history).toBe("more");
    let finish: (value: { messages: SpaceMessage[] }) => void = () => {};
    api.conversationMessages.mockImplementationOnce(
      () => new Promise((resolve) => (finish = resolve)),
    );
    let pending: Promise<void> = Promise.resolve();
    act(() => {
      pending = result.current.loadOlder();
    });
    expect(result.current.history).toBe("loading");
    act(() => result.current.setMessages((current) => current.filter((m) => m.id !== "m51")));
    await act(async () => {
      finish({ messages: newestFirst(41, 50) });
      await pending;
    });
    expect(result.current.history).toBe("more");
    expect(result.current.messages).toHaveLength(49);
  });

  it("has nothing older without a conversation or loaded messages", async () => {
    api.conversationMessages.mockResolvedValue({ messages: [] });
    const { result } = chat();
    await waitFor(() => expect(result.current.loading).toBe(false));
    await act(async () => {
      await result.current.loadOlder();
    });
    expect(api.conversationMessages).toHaveBeenCalledTimes(1);
  });
});

describe("reloading", () => {
  it("fetches the messages and the conversation list again", async () => {
    api.conversationMessages.mockResolvedValue({ messages: newestFirst(1, 2) });
    const { result } = chat();
    await waitFor(() => expect(result.current.messages).toHaveLength(2));
    await waitFor(() => expect(api.conversations).toHaveBeenCalled());
    const before = api.conversations.mock.calls.length;
    act(() => result.current.reload());
    await waitFor(() => expect(api.conversationMessages).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(api.conversations.mock.calls.length).toBeGreaterThan(before));
    act(() => result.current.setError("Typed error"));
    expect(result.current.error).toBe("Typed error");
  });
});
