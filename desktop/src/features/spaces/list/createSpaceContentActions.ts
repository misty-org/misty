import { spacesAPI } from "@/features/spaces/api/api";
import { errorText } from "@/shared/lib/format";
import {
  buildMessageSpans,
  mergeSavedSpaceMessage,
  mergeSpaceMessages,
  noteDeletedSpaceMessage,
} from "@misty/work/spaces/messageList";
import type { SpacesStore } from "./spacesStoreTypes";
type SpacesSet = (
  partial: Partial<SpacesStore> | ((state: SpacesStore) => Partial<SpacesStore>),
) => void;
export function createSpaceContentActions(
  set: SpacesSet,
  get: () => SpacesStore,
): Pick<
  SpacesStore,
  "sendMessage" | "updateMessage" | "deleteMessage" | "toggleMessageReaction" | "markRead"
> {
  return {
    sendMessage: async (
      spaceId,
      text,
      artifactIds = [],
      attachmentIds = [],
      replyToMessageId = "",
      optimisticMessage,
    ) => {
      const trimmed = text.trim();
      if (!trimmed && attachmentIds.length === 0 && artifactIds.length === 0) return;
      set((state) => ({
        sending: true,
        error: null,
        messagesBySpace: optimisticMessage
          ? {
              ...state.messagesBySpace,
              [spaceId]: mergeSpaceMessages(state.messagesBySpace[spaceId] ?? [], [
                optimisticMessage,
              ]),
            }
          : state.messagesBySpace,
      }));
      try {
        const spans =
          optimisticMessage?.content ??
          (trimmed ? buildMessageSpans(trimmed, get().membersBySpace[spaceId] ?? []) : []);
        const sendOpts =
          optimisticMessage?.silent || optimisticMessage?.reply_notify === false
            ? { silent: optimisticMessage.silent, replyNotify: optimisticMessage.reply_notify }
            : undefined;
        const response = sendOpts
          ? await spacesAPI.sendMessage(
              spaceId,
              spans,
              artifactIds,
              attachmentIds,
              replyToMessageId,
              optimisticMessage?.client_nonce,
              "",
              false,
              sendOpts,
            )
          : await spacesAPI.sendMessage(
              spaceId,
              spans,
              artifactIds,
              attachmentIds,
              replyToMessageId,
              optimisticMessage?.client_nonce,
            );
        if (optimisticMessage?.client_nonce) {
          response.message.client_nonce ||= optimisticMessage.client_nonce;
        }
        set((state) => ({
          sending: false,
          error: null,
          messagesBySpace: {
            ...state.messagesBySpace,
            [spaceId]: mergeSpaceMessages(state.messagesBySpace[spaceId] ?? [], [response.message]),
          },
        }));
        return response.message;
      } catch (error) {
        set((state) => ({
          sending: false,
          error: errorText(error),
          messagesBySpace: optimisticMessage
            ? {
                ...state.messagesBySpace,
                [spaceId]: (state.messagesBySpace[spaceId] ?? []).map((message) =>
                  message.client_nonce === optimisticMessage.client_nonce &&
                  message.local_delivery_state === "sending"
                    ? {
                        ...message,
                        local_delivery_state: "failed" as const,
                      }
                    : message,
                ),
              }
            : state.messagesBySpace,
        }));
        throw error;
      }
    },
    updateMessage: async (spaceId, messageId, text, artifactIds = [], content) => {
      set({
        error: null,
      });
      try {
        const spans =
          content ?? buildMessageSpans(text.trim(), get().membersBySpace[spaceId] ?? []);
        const saved = await spacesAPI.updateMessage(spaceId, messageId, spans, artifactIds);
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [spaceId]: mergeSavedSpaceMessage(state.messagesBySpace[spaceId] ?? [], saved),
          },
        }));
      } catch (error) {
        set({
          error: errorText(error),
        });
        throw error;
      }
    },
    deleteMessage: async (spaceId, messageId) => {
      set({
        error: null,
      });
      try {
        await spacesAPI.deleteMessage(spaceId, messageId);
        noteDeletedSpaceMessage(messageId);
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [spaceId]: (state.messagesBySpace[spaceId] ?? []).filter(
              (item) => item.id !== messageId,
            ),
          },
        }));
      } catch (error) {
        set({
          error: errorText(error),
        });
        throw error;
      }
    },
    toggleMessageReaction: async (spaceId, messageId, emoji, reacted) => {
      set({
        error: null,
      });
      try {
        const saved = reacted
          ? await spacesAPI.removeMessageReaction(spaceId, messageId, emoji)
          : await spacesAPI.addMessageReaction(spaceId, messageId, emoji);
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [spaceId]: mergeSavedSpaceMessage(state.messagesBySpace[spaceId] ?? [], saved),
          },
        }));
      } catch (error) {
        set({
          error: errorText(error),
        });
        throw error;
      }
    },
    markRead: async (spaceId, seq) => {
      await spacesAPI.markRead(spaceId, seq);
    },
  };
}
