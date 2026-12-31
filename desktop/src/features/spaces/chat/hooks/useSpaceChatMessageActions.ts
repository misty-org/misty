import type {
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import type { SpaceChatDraft } from "@/features/spaces/chat/composer/useSpaceChatDraft";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  buildMessageSpans,
  mergeSavedSpaceMessage,
  mergeSpaceMessages,
  noteDeletedSpaceMessage,
  type MentionableAgent,
} from "@misty/work/spaces/messageList";
import { parseSilentMessageText } from "@misty/work/spaces/messageNotices";
import { useRef } from "react";
import type { Dispatch, FormEvent, SetStateAction } from "react";
import type { MessageEditingState } from "./useMessageEditing";
export interface SpaceChatMessageActionsOptions {
  spaceId: string;
  conversationId: string;
  currentUser:
    | {
        id: string;
        name: string;
      }
    | undefined;
  activeConversation: SpaceConversation | undefined;
  members: SpaceMember[];
  agents?: MentionableAgent[];
  roles?: readonly { id: string; name: string }[];
  allowBroadcastMentions?: boolean;
  /** Told about each message once the server has it. */
  afterSend?: (message: SpaceMessage) => void;
  draft?: SpaceChatDraft;
  editing: MessageEditingState;
  setGroupMessages: Dispatch<SetStateAction<SpaceMessage[]>>;
  setGroupChatError: (message: string) => void;
  storeSendMessage: (
    spaceId: string,
    text: string,
    fileIds: string[],
    attachmentIds: string[],
    replyToMessageId: string,
    optimisticMessage?: SpaceMessage,
  ) => Promise<SpaceMessage | undefined | void>;
  storeUpdateMessage: (
    spaceId: string,
    messageId: string,
    text: string,
    artifactIds: string[],
    content?: SpaceMessage["content"],
  ) => Promise<unknown>;
  storeDeleteMessage: (spaceId: string, messageId: string) => Promise<unknown>;
  storeToggleReaction: (
    spaceId: string,
    messageId: string,
    emoji: string,
    reacted: boolean,
  ) => Promise<unknown>;
}

export function useSpaceChatMessageActions(options: SpaceChatMessageActionsOptions) {
  const { spaceId, conversationId, members, draft, editing } = options;
  const { setGroupMessages, setGroupChatError } = options;
  const reportConversationError = (error: unknown, fallback: string) => {
    if (conversationId) setGroupChatError(error instanceof Error ? error.message : fallback);
  };
  const sending = useRef(new Set<string>());
  const submit = async (event: FormEvent, activeDraft: SpaceChatDraft | undefined = draft) => {
    event.preventDefault();
    if (!activeDraft || activeDraft.isEmpty) return;
    const rawValue = activeDraft.text.trim();
    const parsedSilent = parseSilentMessageText(rawValue);
    const value = parsedSilent.text.trim();
    if (
      !value &&
      activeDraft.pendingAttachments.length === 0 &&
      activeDraft.selectedArtifacts.length === 0
    )
      return;
    const content = value
      ? buildMessageSpans(value, members, options.agents, options.roles, {
          allowBroadcastMentions: options.allowBroadcastMentions,
        })
      : [];
    const clientNonce = createClientNonce();
    const replyNotify = parsedSilent.silent
      ? false
      : activeDraft.replyToMessageId
        ? activeDraft.replyNotify
        : true;
    const optimisticMessage: SpaceMessage = {
      seq: Date.now(),
      id: `optimistic_${clientNonce}`,
      client_nonce: clientNonce,
      local_delivery_state: "sending",
      space_id: spaceId,
      conversation_id: conversationId || undefined,
      sender_user_id: options.currentUser?.id ?? "",
      sender_name: options.currentUser?.name || "You",
      sender_kind: "person",
      content,
      artifacts: [...activeDraft.selectedArtifacts],
      attachments: [...activeDraft.pendingAttachments],
      reactions: [],
      reply_to_message_id: activeDraft.replyToMessageId || undefined,
      silent: parsedSilent.silent || undefined,
      reply_notify: replyNotify,
      created_at: new Date().toISOString(),
    };
    activeDraft.reset();
    await deliver(optimisticMessage, value);
  };
  const deliver = async (message: SpaceMessage, value: string) => {
    const nonce = message.client_nonce;
    if (!nonce || sending.current.has(nonce)) return;
    sending.current.add(nonce);
    const optimistic = { ...message, local_delivery_state: "sending" as const };
    if (conversationId) {
      setGroupChatError("");
      setGroupMessages((current) => mergeSpaceMessages(current, [optimistic]));
    }
    try {
      if (conversationId) {
        const sendOpts =
          message.silent || message.reply_notify === false
            ? { silent: message.silent, replyNotify: message.reply_notify }
            : undefined;
        const artifactIds = (message.artifacts ?? []).map((artifact) => artifact.id);
        const attachmentIds = message.attachments?.map((item) => item.id) ?? [];
        const replyTo = message.reply_to_message_id ?? "";
        const response = sendOpts
          ? await spacesAPI.sendConversationMessage(
              spaceId,
              conversationId,
              message.content,
              artifactIds,
              attachmentIds,
              replyTo,
              nonce,
              "text",
              "",
              false,
              sendOpts,
            )
          : await spacesAPI.sendConversationMessage(
              spaceId,
              conversationId,
              message.content,
              artifactIds,
              attachmentIds,
              replyTo,
              nonce,
            );
        response.message.client_nonce ||= nonce;
        setGroupMessages((current) => mergeSpaceMessages(current, [response.message]));
        options.afterSend?.(response.message);
      } else {
        const sent = await options.storeSendMessage(
          spaceId,
          value,
          (message.artifacts ?? []).map((artifact) => artifact.id),
          message.attachments?.map((item) => item.id) ?? [],
          message.reply_to_message_id ?? "",
          optimistic,
        );
        if (sent) options.afterSend?.(sent);
      }
    } catch (error) {
      if (conversationId) {
        reportConversationError(error, "The message could not be sent.");
        setGroupMessages((current) =>
          current.map((item) =>
            item.client_nonce === nonce && item.local_delivery_state
              ? { ...item, local_delivery_state: "failed" }
              : item,
          ),
        );
      }
    } finally {
      sending.current.delete(nonce);
    }
  };
  const retry = (message: SpaceMessage) => {
    if (
      message.local_delivery_state !== "failed" ||
      message.sender_user_id !== options.currentUser?.id ||
      (message.conversation_id ?? "") !== conversationId
    )
      return;
    return deliver(
      message,
      message.content
        .map((span) =>
          span.type === "text"
            ? span.text
            : span.type === "mention"
              ? `@${span.label}`
              : span.label,
        )
        .join(""),
    );
  };
  const saveEdited = async (event: FormEvent, message: SpaceMessage) => {
    event.preventDefault();
    const value = editing.editingText.trim();
    if (!value || editing.editSaving) return;
    editing.setEditSaving(true);
    try {
      if (conversationId) {
        const saved = await spacesAPI.updateConversationMessage(
          spaceId,
          conversationId,
          message.id,
          buildMessageSpans(value, members, options.agents, options.roles),
          (message.artifacts ?? []).map((artifact) => artifact.id),
        );
        setGroupMessages((current) => mergeSavedSpaceMessage(current, saved));
      } else {
        await options.storeUpdateMessage(
          spaceId,
          message.id,
          value,
          (message.artifacts ?? []).map((artifact) => artifact.id),
          buildMessageSpans(value, members, options.agents, options.roles),
        );
      }
      editing.cancel(message.id);
    } catch (error) {
      reportConversationError(error, "The message could not be saved.");
    } finally {
      editing.setEditSaving(false);
    }
  };

  const remove = async (message: SpaceMessage): Promise<boolean> => {
    if (message.space_id !== spaceId || (message.conversation_id ?? "") !== conversationId)
      return false;
    try {
      if (conversationId) {
        await spacesAPI.deleteConversationMessage(spaceId, conversationId, message.id);
        noteDeletedSpaceMessage(message.id);
        setGroupMessages((current) => current.filter((item) => item.id !== message.id));
      } else {
        await options.storeDeleteMessage(spaceId, message.id);
      }
      return true;
    } catch (error) {
      reportConversationError(error, "The message could not be deleted.");
      return false;
    }
  };
  const toggleReaction = async (message: SpaceMessage, emoji: string, reacted: boolean) => {
    try {
      if (conversationId) {
        const saved = reacted
          ? await spacesAPI.removeConversationMessageReaction(
              spaceId,
              conversationId,
              message.id,
              emoji,
            )
          : await spacesAPI.addConversationMessageReaction(
              spaceId,
              conversationId,
              message.id,
              emoji,
            );
        setGroupMessages((current) => mergeSavedSpaceMessage(current, saved));
      } else {
        await options.storeToggleReaction(spaceId, message.id, emoji, reacted);
      }
    } catch (error) {
      reportConversationError(error, "The reaction could not be updated.");
    }
  };
  return {
    submit,
    retry,
    saveEdited,
    remove,
    toggleReaction,
  };
}
let fallbackNonce = 0;
function createClientNonce(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `client_${crypto.randomUUID()}`;
  }
  fallbackNonce += 1;
  return `client_${Date.now()}_${fallbackNonce}`;
}
