import { useCallback, useEffect, useRef, useState } from "react";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  MessageAttachment,
  SpaceEvent,
  SpaceMember,
  SpaceMessage,
  SpaceMessageArtifact,
  SpaceThread,
} from "@/features/spaces/api/dto/entities";
import {
  buildMessageSpans,
  mergeSpaceMessages,
  messageFromSpaceEvent,
  patchedBySpaceEvent,
  type MentionableAgent,
} from "@misty/work/spaces/messageList";
import { spacesResyncEvent } from "@/features/spaces/list/spacesResync";
import { readAPISessionGeneration } from "@/api/client/session";
import { isWindowViewing } from "./windowViewing";

const recentRepliesByThread = new Map<string, { messages: SpaceMessage[]; hasOlder: boolean }>();
const maxRecentThreads = 40;
let recentThreadsGeneration = -1;

function rememberThreadReplies(key: string, messages: SpaceMessage[], hasOlder: boolean) {
  recentRepliesByThread.delete(key);
  recentRepliesByThread.set(key, { messages, hasOlder });
  if (recentRepliesByThread.size > maxRecentThreads) {
    recentRepliesByThread.delete(recentRepliesByThread.keys().next().value as string);
  }
}

export function useSpaceThread(options: {
  spaceId: string;
  conversationId: string;
  rootId: string;
  viewShown?: boolean;
  currentUser: { id: string; name: string } | undefined;
  members: SpaceMember[];
  agents?: MentionableAgent[];
  roles?: readonly { id: string; name: string }[];
  allowBroadcastMentions?: boolean;
  /** Told about each message once the server has it. */
  afterSend?: (message: SpaceMessage) => void;
}) {
  const { spaceId, conversationId, rootId } = options;
  const session = readAPISessionGeneration();
  if (recentThreadsGeneration !== session) {
    recentRepliesByThread.clear();
    recentThreadsGeneration = session;
  }
  const threadKey = JSON.stringify([session, spaceId, conversationId, rootId]);
  const warmThread = rootId ? recentRepliesByThread.get(threadKey) : undefined;
  const [replies, setReplies] = useState<SpaceMessage[]>(() => warmThread?.messages ?? []);
  const [thread, setThread] = useState<SpaceThread | undefined>(undefined);
  const [loading, setLoading] = useState(() => Boolean(rootId && !warmThread));
  const [loadingOlder, setLoadingOlder] = useState(false);
  const [hasOlder, setHasOlder] = useState(() => warmThread?.hasOlder ?? false);
  const [error, setError] = useState("");
  const sending = useRef(new Set<string>());
  const loadingOlderRef = useRef(false);
  const activeThreadRef = useRef("");
  const latest = useRef(options);
  latest.current = options;

  const unreadWhileAway = useRef("");
  const markRead = useCallback(() => {
    if (session !== readAPISessionGeneration() || activeThreadRef.current !== threadKey) return;
    if (latest.current.viewShown === false || !isWindowViewing()) {
      unreadWhileAway.current = threadKey;
      return;
    }
    unreadWhileAway.current = "";
    void spacesAPI.markThreadRead(spaceId, rootId).catch(() => undefined);
  }, [spaceId, rootId, session, threadKey]);

  useEffect(() => {
    if (!rootId || options.viewShown === false) return;
    const back = () => {
      if (unreadWhileAway.current === threadKey) markRead();
    };
    back();
    document.addEventListener("visibilitychange", back);
    window.addEventListener("focus", back);
    return () => {
      document.removeEventListener("visibilitychange", back);
      window.removeEventListener("focus", back);
    };
  }, [rootId, threadKey, markRead, options.viewShown]);

  useEffect(() => {
    if (!rootId) {
      setReplies([]);
      setThread(undefined);
      setHasOlder(false);
      setLoading(false);
      return;
    }
    let active = true;
    activeThreadRef.current = threadKey;
    const warm = recentRepliesByThread.get(threadKey);
    setReplies(warm?.messages ?? []);
    setLoading(!warm);
    setHasOlder(warm?.hasOlder ?? false);
    setLoadingOlder(false);
    loadingOlderRef.current = false;
    setError("");
    const paintSaved = (saved: { messages: SpaceMessage[]; has_older: boolean }) => {
      if (!active) return;
      setReplies((current) => {
        const next = current.length ? current : saved.messages;
        rememberThreadReplies(threadKey, next, saved.has_older && next.length > 0);
        return next;
      });
      setHasOlder(saved.has_older && saved.messages.length > 0);
      setLoading(false);
    };
    const loadMeta = () => {
      if (typeof spacesAPI.getThread !== "function") return Promise.resolve();
      return spacesAPI
        .getThread(spaceId, rootId)
        .then(({ thread: loaded }) => {
          if (active) setThread(loaded);
        })
        .catch((reason) => {
          if (
            active &&
            reason instanceof Error &&
            "status" in reason &&
            ((reason as { status?: number }).status === 403 ||
              (reason as { status?: number }).status === 404)
          ) {
            setThread(undefined);
            setReplies([]);
            setError("You no longer have access to this thread.");
          }
        });
    };
    const load = () => {
      void loadMeta();
      return spacesAPI
        .threadReplies(spaceId, rootId, 0, paintSaved)
        .then(({ messages, has_older }) => {
          if (!active) return;
          const nextHasOlder = has_older && messages.length > 0;
          setReplies((current) => {
            const next = mergeSpaceMessages(current, messages);
            rememberThreadReplies(threadKey, next, nextHasOlder);
            return next;
          });
          setHasOlder(nextHasOlder);
          setError("");
          markRead();
        })
        .catch((reason) => {
          if (active)
            setError(reason instanceof Error ? reason.message : "This thread could not be loaded.");
        })
        .finally(() => {
          if (active) setLoading(false);
        });
    };
    void load();
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ spaceId?: string; event?: SpaceEvent }>).detail;
      if (detail?.spaceId !== spaceId || !detail.event) return;
      if (
        detail.event.type.startsWith("thread.") &&
        detail.event.payload.thread_root_id === rootId
      ) {
        void loadMeta();
        return;
      }
      const deletedId =
        detail.event.type === "message.deleted" &&
        typeof detail.event.payload.message_id === "string"
          ? detail.event.payload.message_id
          : "";
      if (deletedId) {
        setReplies((current) => current.filter((message) => message.id !== deletedId));
        return;
      }
      const included = messageFromSpaceEvent(detail.event);
      if (!included) {
        const spaceEvent = detail.event;
        const me = latest.current.currentUser?.id ?? "";
        setReplies((current) => patchedBySpaceEvent(current, spaceEvent, me) ?? current);
        return;
      }
      if (included.thread_root_id !== rootId) return;
      setReplies((current) => mergeSpaceMessages(current, [included]));
      if (detail.event.type === "message.created") markRead();
    };
    const resync = () => void load();
    window.addEventListener("misty:space-message-event", onEvent);
    window.addEventListener(spacesResyncEvent, resync);
    return () => {
      active = false;
      if (activeThreadRef.current === threadKey) activeThreadRef.current = "";
      window.removeEventListener("misty:space-message-event", onEvent);
      window.removeEventListener(spacesResyncEvent, resync);
    };
  }, [spaceId, rootId, markRead, threadKey]);

  const loadOlder = useCallback(async () => {
    const oldest = replies.find((message) => !message.local_delivery_state);
    if (!hasOlder || !oldest || loadingOlderRef.current) return false;
    loadingOlderRef.current = true;
    setLoadingOlder(true);
    try {
      const page = await spacesAPI.threadReplies(spaceId, rootId, oldest.seq);
      if (activeThreadRef.current !== threadKey) return false;
      setReplies((current) => mergeSpaceMessages(current, page.messages));
      setHasOlder(page.has_older && page.messages.length > 0);
      setError("");
      return page.messages.length > 0;
    } catch (reason) {
      if (activeThreadRef.current === threadKey)
        setError(reason instanceof Error ? reason.message : "Older replies could not be loaded.");
      return false;
    } finally {
      if (activeThreadRef.current === threadKey) {
        loadingOlderRef.current = false;
        setLoadingOlder(false);
      }
    }
  }, [hasOlder, replies, rootId, spaceId, threadKey]);

  const deliver = useCallback(
    async (optimistic: SpaceMessage, alsoSendToChannel = false) => {
      const current = latest.current;
      const nonce = optimistic.client_nonce;
      if (
        !nonce ||
        !current.currentUser ||
        sending.current.has(nonce) ||
        activeThreadRef.current !== threadKey ||
        session !== readAPISessionGeneration()
      )
        return;
      sending.current.add(nonce);
      const content = optimistic.content;
      const artifactIds = (optimistic.artifacts ?? []).map((item) => item.id);
      const attachmentIds = (optimistic.attachments ?? []).map((item) => item.id);
      // Acknowledgements can arrive after switching threads. Store them with
      // their original thread so a failed reply can be retried on return.
      const update = (patch: (list: SpaceMessage[]) => SpaceMessage[]) => {
        if (session !== readAPISessionGeneration()) return;
        const cached = recentRepliesByThread.get(threadKey);
        rememberThreadReplies(threadKey, patch(cached?.messages ?? []), cached?.hasOlder ?? false);
        if (activeThreadRef.current === threadKey) setReplies(patch);
      };
      setError("");
      update((list) =>
        mergeSpaceMessages(list, [{ ...optimistic, local_delivery_state: "sending" }]),
      );
      try {
        const response = conversationId
          ? await spacesAPI.sendConversationMessage(
              spaceId,
              conversationId,
              content,
              artifactIds,
              attachmentIds,
              "",
              nonce,
              "text",
              rootId,
              alsoSendToChannel,
            )
          : await spacesAPI.sendMessage(
              spaceId,
              content,
              artifactIds,
              attachmentIds,
              "",
              nonce,
              rootId,
              alsoSendToChannel,
            );
        response.message.client_nonce ||= nonce;
        update((list) => mergeSpaceMessages(list, [response.message]));
        current.afterSend?.(response.message);
      } catch (reason) {
        if (session === readAPISessionGeneration() && activeThreadRef.current === threadKey)
          setError(reason instanceof Error ? reason.message : "The reply could not be sent.");
        update((list) =>
          list.map((message) =>
            message.client_nonce === nonce && message.local_delivery_state
              ? { ...message, local_delivery_state: "failed" }
              : message,
          ),
        );
      } finally {
        sending.current.delete(nonce);
      }
    },
    [spaceId, conversationId, rootId, session, threadKey],
  );

  const retry = useCallback(
    (message: SpaceMessage) => {
      if (
        message.local_delivery_state !== "failed" ||
        message.space_id !== spaceId ||
        (message.conversation_id ?? "") !== conversationId ||
        message.thread_root_id !== rootId ||
        message.sender_user_id !== latest.current.currentUser?.id
      )
        return;
      return deliver(message);
    },
    [deliver, rootId, spaceId, conversationId],
  );

  const send = useCallback(
    async (
      input:
        | string
        | {
            text: string;
            attachments?: MessageAttachment[];
            artifacts?: SpaceMessageArtifact[];
            alsoSendToChannel?: boolean;
          },
    ) => {
      const payload = typeof input === "string" ? { text: input } : input;
      const value = payload.text.trim();
      const attachments = payload.attachments ?? [];
      const artifacts = payload.artifacts ?? [];
      const current = latest.current;
      if ((!value && attachments.length === 0 && artifacts.length === 0) || !current.currentUser)
        return;
      const nonce = `thread_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
      const content = value
        ? buildMessageSpans(value, current.members, current.agents, current.roles, {
            allowBroadcastMentions: current.allowBroadcastMentions,
          })
        : [];
      const optimistic: SpaceMessage = {
        seq: Date.now(),
        id: `optimistic_${nonce}`,
        client_nonce: nonce,
        local_delivery_state: "sending",
        space_id: spaceId,
        conversation_id: conversationId || undefined,
        sender_user_id: current.currentUser.id,
        sender_name: current.currentUser.name || "You",
        sender_kind: "person",
        content,
        artifacts,
        attachments,
        reactions: [],
        thread_root_id: rootId,
        created_at: new Date().toISOString(),
      };
      await deliver(optimistic, Boolean(payload.alsoSendToChannel));
    },
    [deliver, rootId, spaceId, conversationId],
  );

  const updateReply = useCallback(
    async (message: SpaceMessage, nextText: string) => {
      const current = latest.current;
      const content = buildMessageSpans(
        nextText.trim(),
        current.members,
        current.agents,
        current.roles,
        { allowBroadcastMentions: current.allowBroadcastMentions },
      );
      const artifactIds = (message.artifacts ?? []).map((item) => item.id);
      const updated = conversationId
        ? await spacesAPI.updateConversationMessage(
            spaceId,
            conversationId,
            message.id,
            content,
            artifactIds,
          )
        : await spacesAPI.updateMessage(spaceId, message.id, content, artifactIds);
      setReplies((list) => list.map((item) => (item.id === updated.id ? updated : item)));
      return updated;
    },
    [spaceId, conversationId],
  );

  const deleteReply = useCallback(
    async (message: SpaceMessage) => {
      if (conversationId) {
        await spacesAPI.deleteConversationMessage(spaceId, conversationId, message.id);
      } else {
        await spacesAPI.deleteMessage(spaceId, message.id);
      }
      setReplies((list) => list.filter((item) => item.id !== message.id));
    },
    [spaceId, conversationId],
  );

  const toggleReaction = useCallback(
    async (message: SpaceMessage, emoji: string, reacted: boolean) => {
      const updated = conversationId
        ? reacted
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
            )
        : reacted
          ? await spacesAPI.removeMessageReaction(spaceId, message.id, emoji)
          : await spacesAPI.addMessageReaction(spaceId, message.id, emoji);
      setReplies((list) => list.map((item) => (item.id === updated.id ? updated : item)));
    },
    [spaceId, conversationId],
  );

  return {
    thread,
    setThread,
    replies,
    loading,
    loadingOlder,
    hasOlder,
    error,
    loadOlder,
    send,
    retry,
    updateReply,
    deleteReply,
    toggleReaction,
  };
}
