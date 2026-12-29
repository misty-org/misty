import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook } from "@testing-library/react";
import type { FormEvent } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { forgetDeletedSpaceMessages } from "@misty/work/spaces/message_list";
import {
  useSpaceChatMessageActions,
  type SpaceChatMessageActionsOptions,
} from "./use_space_chat_message_actions";

const api = vi.hoisted(() => ({
  sendConversationMessage: vi.fn(),
  updateConversationMessage: vi.fn(),
  deleteConversationMessage: vi.fn(),
  addConversationMessageReaction: vi.fn(),
  removeConversationMessageReaction: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

const form = { preventDefault: vi.fn() } as unknown as FormEvent;

function message(id: string, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq: 1,
    space_id: "s",
    conversation_id: "c",
    sender_user_id: "me",
    sender_name: "Me",
    sender_kind: "person",
    content: [{ type: "text", text: "hello" }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30",
    ...extra,
  };
}

function setup(overrides: Partial<SpaceChatMessageActionsOptions> = {}) {
  const state = { messages: [] as SpaceMessage[] };
  const errors: string[] = [];
  const editing = {
    editingText: "edited text",
    editSaving: false,
    setEditSaving: vi.fn(),
    cancel: vi.fn(),
  };
  const draft = {
    isEmpty: false,
    text: "  hi there  ",
    selectedArtifacts: [{ id: "f1", name: "a.png" }],
    pendingAttachments: [{ id: "att1" }],
    replyToMessageId: "parent",
    reset: vi.fn(),
  };
  const options = {
    spaceId: "s",
    conversationId: "c",
    currentUser: { id: "me", name: "Me" },
    activeConversation: undefined,
    members: [],
    draft,
    editing,
    setGroupMessages: (update: SpaceMessage[] | ((current: SpaceMessage[]) => SpaceMessage[])) => {
      state.messages = typeof update === "function" ? update(state.messages) : update;
    },
    setGroupChatError: (text: string) => errors.push(text),
    storeSendMessage: vi.fn(async () => undefined),
    storeUpdateMessage: vi.fn(async () => undefined),
    storeDeleteMessage: vi.fn(async () => undefined),
    storeToggleReaction: vi.fn(async () => undefined),
    ...overrides,
  } as unknown as SpaceChatMessageActionsOptions;
  const hook = renderHook(() => useSpaceChatMessageActions(options));
  return { hook, state, errors, editing, draft, options };
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
});

afterEach(() => {
  cleanup();
  forgetDeletedSpaceMessages();
});

describe("sending in a conversation", () => {
  it("clears the draft, shows the message at once and swaps in the saved one", async () => {
    const { hook, state, draft } = setup();
    api.sendConversationMessage.mockImplementation(async (...args: unknown[]) => ({
      message: message("saved", { client_nonce: "", seq: 5 }),
      args,
    }));
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(draft.reset).toHaveBeenCalled();
    const [space, conversation, content, files, attachments, reply, nonce] =
      api.sendConversationMessage.mock.calls[0];
    expect([space, conversation, content, files, attachments, reply]).toEqual([
      "s",
      "c",
      [{ type: "text", text: "hi there" }],
      ["f1"],
      ["att1"],
      "parent",
    ]);
    expect(String(nonce)).toMatch(/^client_/);
    expect(state.messages.map((m) => m.id)).toEqual(["saved"]);
    expect(state.messages[0].client_nonce).toBe(nonce);
  });

  it("sends nothing from an empty draft", async () => {
    const { hook, draft } = setup();
    draft.isEmpty = true;
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(api.sendConversationMessage).not.toHaveBeenCalled();
  });

  it("marks the message failed and says why", async () => {
    const { hook, state, errors } = setup();
    api.sendConversationMessage.mockRejectedValue(new Error("Too big"));
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(errors).toContain("Too big");
    expect(state.messages[0].local_delivery_state).toBe("failed");
  });

  it("says a plain reason for an odd failure", async () => {
    const { hook, errors } = setup();
    api.sendConversationMessage.mockRejectedValue("x");
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(errors).toContain("The message could not be sent.");
  });
});

describe("sending in the Space's chat", () => {
  it("hands the message to the store", async () => {
    const storeSendMessage = vi.fn(async () => message("sent", { sender_user_id: "me" }));
    const { hook } = setup({ conversationId: "", storeSendMessage } as never);
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(storeSendMessage).toHaveBeenCalledWith(
      "s",
      "hi there",
      ["f1"],
      ["att1"],
      "parent",
      expect.objectContaining({ local_delivery_state: "sending" }),
    );
  });

  it("starts what follows a message only once the server has it", async () => {
    const afterSend = vi.fn();
    const storeSendMessage = vi.fn(async () => message("sent", { sender_user_id: "me" }));
    const { hook } = setup({ conversationId: "", afterSend, storeSendMessage } as never);
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(afterSend).toHaveBeenCalledWith(expect.objectContaining({ id: "sent" }));

    afterSend.mockClear();
    storeSendMessage.mockRejectedValue(new Error("offline"));
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(afterSend).not.toHaveBeenCalled();
  });

  it("leaves a store failure to the store", async () => {
    useSpacesStore.setState({ messagesBySpace: {}, error: "" });
    const storeSendMessage = vi.fn(async () => {
      throw new Error("store failed");
    });
    const { hook } = setup({ conversationId: "", storeSendMessage } as never);
    await act(async () => {
      await hook.result.current.submit(form);
    });
    expect(useSpacesStore.getState().messagesBySpace.s).toBeUndefined();
  });
});

describe("retrying", () => {
  it("only retries the person's own failed message in this chat", async () => {
    const { hook } = setup();
    api.sendConversationMessage.mockResolvedValue({ message: message("saved") });
    const failed = message("f", {
      local_delivery_state: "failed",
      client_nonce: "n",
      content: [
        { type: "text", text: "hi " },
        { type: "mention", user_id: "u", label: "Ana" },
      ],
    });
    await act(async () => {
      await hook.result.current.retry({ ...failed, local_delivery_state: undefined });
      await hook.result.current.retry({ ...failed, sender_user_id: "other" });
      await hook.result.current.retry({ ...failed, conversation_id: "elsewhere" });
    });
    expect(api.sendConversationMessage).not.toHaveBeenCalled();
    await act(async () => {
      await hook.result.current.retry(failed);
    });
    expect(api.sendConversationMessage).toHaveBeenCalledTimes(1);
  });

  it("rebuilds the text of a failed Space message for the store", async () => {
    const storeSendMessage = vi.fn<SpaceChatMessageActionsOptions["storeSendMessage"]>(
      async () => undefined,
    );
    const { hook } = setup({ conversationId: "", storeSendMessage });
    const failed = message("f", {
      conversation_id: undefined,
      local_delivery_state: "failed",
      client_nonce: "n",
      content: [
        { type: "text", text: "hi " },
        { type: "mention", user_id: "u", label: "Ana" },
      ],
    });
    await act(async () => {
      await hook.result.current.retry(failed);
    });
    expect(storeSendMessage.mock.calls[0][1]).toBe("hi @Ana");
  });
});

describe("editing", () => {
  it("saves an edit in a conversation and closes the editor", async () => {
    const { hook, state, editing } = setup();
    state.messages = [message("m")];
    api.updateConversationMessage.mockResolvedValue(
      message("m", { content: [{ type: "text", text: "edited text" }] }),
    );
    await act(async () => {
      await hook.result.current.saveEdited(form, message("m"));
    });
    expect(api.updateConversationMessage).toHaveBeenCalledWith(
      "s",
      "c",
      "m",
      [{ type: "text", text: "edited text" }],
      [],
    );
    expect(state.messages[0].content).toEqual([{ type: "text", text: "edited text" }]);
    expect(editing.cancel).toHaveBeenCalledWith("m");
    expect(editing.setEditSaving).toHaveBeenLastCalledWith(false);
  });

  it("hands a Space chat edit to the store", async () => {
    const { hook, options } = setup({ conversationId: "" } as never);
    await act(async () => {
      await hook.result.current.saveEdited(form, message("m"));
    });
    expect(options.storeUpdateMessage).toHaveBeenCalledWith(
      "s",
      "m",
      "edited text",
      [],
      [{ type: "text", text: "edited text" }],
    );
  });

  it("doesn't save a blank edit or one already saving, and reports a failure", async () => {
    const { hook, editing, errors } = setup();
    editing.editingText = "  ";
    await act(async () => {
      await hook.result.current.saveEdited(form, message("m"));
    });
    editing.editingText = "x";
    editing.editSaving = true;
    await act(async () => {
      await hook.result.current.saveEdited(form, message("m"));
    });
    expect(api.updateConversationMessage).not.toHaveBeenCalled();
    editing.editSaving = false;
    api.updateConversationMessage.mockRejectedValue("x");
    await act(async () => {
      await hook.result.current.saveEdited(form, message("m"));
    });
    expect(errors).toContain("The message could not be saved.");
    expect(editing.cancel).not.toHaveBeenCalled();
  });
});

describe("deleting", () => {
  it("deletes a conversation message and drops it from the list", async () => {
    const { hook, state } = setup();
    state.messages = [message("m"), message("n", { seq: 2 })];
    api.deleteConversationMessage.mockResolvedValue(undefined);
    let done = false;
    await act(async () => {
      done = await hook.result.current.remove(message("m"));
    });
    expect(done).toBe(true);
    expect(state.messages.map((m) => m.id)).toEqual(["n"]);
  });

  it("won't delete a message from another chat, and says when deleting fails", async () => {
    const { hook, errors } = setup();
    let done = true;
    await act(async () => {
      done = await hook.result.current.remove(message("m", { space_id: "other" }));
    });
    expect(done).toBe(false);
    api.deleteConversationMessage.mockRejectedValue(new Error("Not yours"));
    await act(async () => {
      done = await hook.result.current.remove(message("m"));
    });
    expect(done).toBe(false);
    expect(errors).toContain("Not yours");
  });

  it("hands a Space chat delete to the store", async () => {
    const { hook, options } = setup({ conversationId: "" } as never);
    await act(async () => {
      await hook.result.current.remove(message("m", { conversation_id: undefined }));
    });
    expect(options.storeDeleteMessage).toHaveBeenCalledWith("s", "m");
  });
});

describe("reactions", () => {
  it("adds and takes back a reaction in a conversation", async () => {
    const { hook, state } = setup();
    state.messages = [message("m")];
    api.addConversationMessageReaction.mockResolvedValue(
      message("m", { reactions: [{ emoji: "👍", count: 1, reacted_by_me: true }] }),
    );
    api.removeConversationMessageReaction.mockResolvedValue(message("m", { reactions: [] }));
    await act(async () => {
      await hook.result.current.toggleReaction(message("m"), "👍", false);
    });
    expect(state.messages[0].reactions).toHaveLength(1);
    await act(async () => {
      await hook.result.current.toggleReaction(message("m"), "👍", true);
    });
    expect(api.removeConversationMessageReaction).toHaveBeenCalledWith("s", "c", "m", "👍");
    expect(state.messages[0].reactions).toEqual([]);
  });

  it("hands Space chat reactions to the store and reports failures", async () => {
    const spaceChat = setup({ conversationId: "" } as never);
    await act(async () => {
      await spaceChat.hook.result.current.toggleReaction(message("m"), "👍", true);
    });
    expect(spaceChat.options.storeToggleReaction).toHaveBeenCalledWith("s", "m", "👍", true);
    const conversation = setup();
    api.addConversationMessageReaction.mockRejectedValue("x");
    await act(async () => {
      await conversation.hook.result.current.toggleReaction(message("m"), "👍", false);
    });
    expect(conversation.errors).toContain("The reaction could not be updated.");
  });
});
