import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  useSpaceChatMessageActions,
  type SpaceChatMessageActionsOptions,
} from "./use_space_chat_message_actions";
const api = vi.hoisted(() => ({ sendConversationMessage: vi.fn() }));
vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));
afterEach(cleanup);
it("retries the original nonce and payload without touching the current draft", async () => {
  const failed: SpaceMessage = {
    id: "optimistic_original",
    seq: 1,
    client_nonce: "original",
    space_id: "s",
    conversation_id: "c",
    sender_user_id: "me",
    sender_name: "You",
    sender_kind: "person",
    content: [{ type: "text", text: "Original" }],
    artifacts: [{ id: "file", name: "a.png", mime: "image/png", size: 1, current_version: 1 }],
    reply_to_message_id: "reply",
    created_at: "2026-09-30",
    local_delivery_state: "failed",
  };
  let messages = [failed];
  const reset = vi.fn();
  const options = {
    spaceId: "s",
    conversationId: "c",
    currentUser: { id: "me", name: "You" },
    members: [],
    draft: { text: "New draft", reset },
    editing: {},
    setGroupMessages: (update: any) => {
      messages = typeof update === "function" ? update(messages) : update;
    },
    setGroupChatError: vi.fn(),
  } as unknown as SpaceChatMessageActionsOptions;
  api.sendConversationMessage.mockResolvedValue({
    message: { ...failed, id: "saved", local_delivery_state: undefined },
  });
  const { result } = renderHook(() => useSpaceChatMessageActions(options));
  await act(async () => {
    await result.current.retry(failed);
  });
  expect(api.sendConversationMessage).toHaveBeenCalledWith(
    "s",
    "c",
    failed.content,
    ["file"],
    [],
    "reply",
    "original",
  );
  expect(reset).not.toHaveBeenCalled();
  expect(messages).toHaveLength(1);
  expect(messages[0].id).toBe("saved");
});
