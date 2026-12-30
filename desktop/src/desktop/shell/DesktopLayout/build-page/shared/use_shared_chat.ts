import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { skippedAnswer } from "@misty/work/turns/question_answers";
import { sendHostRequest } from "@/features/account";
import { baseTurnItems, seedTurnItems, type TurnAnswers } from "@/features/agents/transcript";
import { spacesAPI } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { typingLabel } from "@/shared/lib/typing_label";
import {
  chatFileToBlob,
  type ChatFile,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chat_files";
import { replyInChat } from "@/desktop/shell/DesktopLayout/build-page/workspaces/UseChatReply";
import {
  memberOf,
  type SharedChat,
  type SharedTurn,
  type SharedWorkspace,
} from "@misty/work/spaces/shared_workspaces";
import {
  isPlainSharedQuestion,
  questionResponderName,
  sharedQuestionErrorText,
} from "@misty/work/spaces/shared_questions";
import type { ItemOf } from "@misty/work/turns/turn_item_types";
import { questionWaiting } from "@misty/work/turns/turn_view";
import { sharedWorkspacesAPI } from "./shared_api";
import {
  applySharedReactionEvent,
  applySharedTypingEvent,
  loadSharedReactions,
  setSharedReplyTarget,
  sharedTypingKey,
  toggleSharedReaction,
  useSharedCollabStore,
} from "./shared_collab_store";
import { useSharedCollabEvents } from "./shared_events";
import { sharedHere } from "./shared_native";
import type { SpacePeople } from "./shared_people";
import { keepSharedChat, keepSharedTurn, loadOlderTurns, loadSharedTurns } from "./shared_store";
import { sharedConversation, turnWaits, type SharedTurnView } from "./shared_transcript";
import { refreshSharedWorkspaces, useOpenSharedWorkspace } from "./use_shared_workspaces";

const titleLength = 60;
const typingRefreshMs = 2_500;
const typingIdleMs = 3_000;
const noConversation = { views: [] as SharedTurnView[], conversation: undefined };
const noTypingByUser: Record<string, number> = {};

/** A chat is named after the first line of its first message. */
export function titleOf(text: string) {
  const line = text.trim().split("\n")[0]!.replace(/\s+/g, " ").trim();
  if (line.length <= titleLength) return line;
  const end = line.slice(0, titleLength + 1).lastIndexOf(" ");
  return line.slice(0, end > titleLength / 2 ? end : titleLength).trim();
}

/** Puts the steps of each turn where the transcript reads them, only when the turn changed. */
function useTurnSteps(views: readonly SharedTurnView[]) {
  const placed = useRef(new Map<string, SharedTurn>());
  useEffect(() => {
    for (const { runId, items, live, turn } of views) {
      if (!items.length || placed.current.get(runId) === turn) continue;
      placed.current.set(runId, turn);
      if (live) baseTurnItems(runId, items);
      else seedTurnItems(runId, items);
    }
  }, [views]);
}

/**
 * Approvals and plans always go strictly to the person whose turn it is.
 * Plain questions may also be answered by teammates when the sender enabled `allow_teammate_answers`
 * for this workspace and their computer is online (independently checked by server and host).
 */
export function answersFor(
  views: readonly SharedTurnView[],
  userId: string,
  deviceId: string | null,
  workspace?: SharedWorkspace,
  people?: SpacePeople,
): TurnAnswers {
  const viewOf = (runId: string) => views.find((view) => view.runId === runId);
  const turnOf = (runId: string) => viewOf(runId)?.turn;
  const mine = (runId: string) => {
    const turn = turnOf(runId);
    return turn?.user_id === userId && turn.state === "running" && Boolean(turn.device_id);
  };
  const senderAllowsTeammates = (turn: SharedTurn | undefined) =>
    Boolean(
      workspace &&
      turn &&
      turn.state === "running" &&
      turn.device_id &&
      memberOf(workspace, turn.user_id)?.allow_teammate_answers,
    );
  const senderOnline = (turn: SharedTurn | undefined) =>
    Boolean(workspace && turn && memberOf(workspace, turn.user_id)?.online);
  const asked = (runId: string) => {
    const turn = turnOf(runId);
    if (!turn || !mine(runId)) throw new Error("Only the person whose turn it is can answer.");
    return turn;
  };
  const isHere = (turn: SharedTurn) => Boolean(deviceId) && turn.device_id === deviceId;
  const teammateMayAnswerQuestion = (runId: string, item: ItemOf<"input_request">) => {
    const turn = turnOf(runId);
    if (!turn || turn.user_id === userId) return false;
    return senderAllowsTeammates(turn) && senderOnline(turn) && isPlainSharedQuestion(item);
  };
  return {
    mayAnswer: mine,
    mayAnswerQuestion: (runId, item) => mine(runId) || teammateMayAnswerQuestion(runId, item),
    maySkipQuestion: (runId) => mine(runId),
    questionHint: (runId, item) => {
      if (!questionWaiting(item)) return undefined;
      const turn = turnOf(runId);
      if (!turn || turn.state !== "running") return undefined;
      if (turn.user_id === userId) {
        return senderAllowsTeammates(turn) && isPlainSharedQuestion(item)
          ? "Teammates can also answer this question"
          : undefined;
      }
      if (senderAllowsTeammates(turn) && isPlainSharedQuestion(item)) {
        return senderOnline(turn) ? "Open to teammates" : "The sender’s computer is offline.";
      }
      return undefined;
    },
    questionAnsweredBy: (runId, item) =>
      questionResponderName(item, turnOf(runId), userId, people?.nameOf ?? (() => "Someone")),
    notesInComposer: false,
    answer: async (runId, requestId, decision) => {
      const turn = asked(runId);
      if (isHere(turn)) {
        await sharedHere.approve(turn.id, requestId, decision);
        return;
      }
      await sendHostRequest(turn.device_id, "remote.turn.answer", {
        session: `shared-turn-${turn.id}`,
        request_id: requestId,
        answer: { kind: "approval", answer: decision },
      });
    },
    answerQuestion: async (runId, requestId, answers) => {
      const view = viewOf(runId);
      const turn = view?.turn;
      if (turn && mine(runId)) {
        if (isHere(turn)) {
          await sharedHere.answer(turn.id, requestId, answers);
          return;
        }
        await sendHostRequest(turn.device_id, "remote.turn.answer", {
          session: `shared-turn-${turn.id}`,
          request_id: requestId,
          answer: answers ? { kind: "input", answer: answers } : skippedAnswer(turn.engine_id),
        });
        return;
      }
      if (!workspace || !turn || turn.state !== "running" || !turn.device_id) {
        throw new Error("Only the person whose turn it is can answer.");
      }
      if (!senderAllowsTeammates(turn)) {
        throw new Error("Only the sender can answer questions in this workspace.");
      }
      if (!senderOnline(turn)) {
        throw new Error("The sender’s computer is offline.");
      }
      const item = view?.items.find(
        (candidate): candidate is ItemOf<"input_request"> =>
          candidate.type === "input_request" && candidate.requestId === requestId,
      );
      if (!item || !isPlainSharedQuestion(item)) {
        throw new Error("Only the sender can answer this request.");
      }
      if (!answers || Object.keys(answers).length === 0) {
        throw new Error("Enter an answer first.");
      }
      try {
        await sharedWorkspacesAPI.answerQuestion(
          workspace.space_id,
          workspace.id,
          turn.id,
          requestId,
          answers,
        );
        void loadSharedTurns(workspace.space_id, workspace.id, turn.chat_id);
      } catch (error) {
        void loadSharedTurns(workspace.space_id, workspace.id, turn.chat_id);
        throw new Error(sharedQuestionErrorText(error));
      }
    },
    decidePlan: () =>
      Promise.reject(new Error("Say what to do with this plan in your next message.")),
  };
}

/** Whether a message went out, or why not: this person still has steps to do, or it just failed. */
export type Sent = "sent" | "not_ready" | "failed";

/** Optional files and reply link accompanying a shared workspace message. */
export interface SharedSendOptions {
  files?: readonly ChatFile[];
  replyToTurnId?: string;
}

async function uploadSharedAttachments(
  spaceId: string,
  files: readonly ChatFile[],
): Promise<{ attachmentIds: string[]; uploadIds: string[] }> {
  const attachmentIds: string[] = [];
  const uploadIds: string[] = [];
  try {
    for (const file of files) {
      const blob = await chatFileToBlob(file);
      const uploaded = await spacesAPI.uploadLibraryBlob(spaceId, blob, file.name, "attachment");
      const attachment = uploaded.attachment;
      if (!attachment?.id) {
        throw new Error(`Misty could not upload ${file.name}.`);
      }
      attachmentIds.push(attachment.id);
      if (attachment.upload_id) uploadIds.push(attachment.upload_id);
    }
    return { attachmentIds, uploadIds };
  } catch (error) {
    for (const uploadId of uploadIds) {
      void spacesAPI.discardUnsentAttachment(spaceId, uploadId).catch(() => undefined);
    }
    throw error;
  }
}

/** One shared chat: its messages, what runs and waits, reactions, live typing, and sending to it. */
export function useSharedChat({
  workspace,
  chatId,
  userId,
  deviceId,
  people,
}: {
  workspace: SharedWorkspace;
  /** The chat that was picked. Nothing picked shows the newest one. */
  chatId: string | undefined;
  userId: string;
  deviceId: string | null;
  people: SpacePeople;
}) {
  const { id, space_id: spaceId, engine_id: engineId } = workspace;
  // A new chat exists only here until its first message is sent.
  const [draft, setDraft] = useState<SharedChat>();
  // The very first chat has its id before it is there, so what is typed for it stays where it is.
  const [firstId] = useState(() => crypto.randomUUID());
  const [picked, setPicked] = useState(chatId);
  useEffect(() => {
    if (chatId) setPicked(chatId);
  }, [chatId]);
  const known = useOpenSharedWorkspace(spaceId, id, picked === draft?.id ? undefined : picked);
  const chats = useMemo(
    () =>
      draft && !known.chats.some((item) => item.id === draft.id)
        ? [...known.chats, draft]
        : known.chats,
    [draft, known.chats],
  );
  const chat = chats.find((item) => item.id === picked);
  const newest = known.chats.at(-1)?.id;
  useEffect(() => {
    // The one in the address may be gone, and at first none is picked.
    if (known.chatsLoaded && !chat) setPicked(newest);
  }, [chat, known.chatsLoaded, newest]);

  const newChat = () => {
    const made = draft ?? {
      id: known.chats.length ? crypto.randomUUID() : firstId,
      title: "New chat",
      created_by: userId,
      created_at: new Date().toISOString(),
    };
    setDraft(made);
    setPicked(made.id);
  };

  const viewer = useMemo(() => ({ id: userId, ...people }), [people, userId]);
  const { views, conversation } = useMemo(
    () => (chat ? sharedConversation(chat, known.turns, viewer) : noConversation),
    [chat, known.turns, viewer],
  );
  // The agent may ask something in a chat that isn't open, so this looks at what runs in any of them.
  const mine = known.queue.find((turn) => turn.state === "running" && turn.user_id === userId);
  const waitingForMe = useMemo(() => Boolean(mine && turnWaits(mine, viewer)), [mine, viewer]);
  useTurnSteps(views);
  const answers = useMemo(
    () => answersFor(views, userId, deviceId, workspace, people),
    [deviceId, people, userId, views, workspace],
  );

  const chatKey = chat?.id ?? firstId;
  const shownId = chat && chat !== draft ? chat.id : undefined;

  // Load reactions whenever the open chat changes, and sync live reactions + ephemeral typing.
  useEffect(() => {
    if (shownId) void loadSharedReactions(spaceId, id, shownId);
  }, [id, shownId, spaceId]);

  useSharedCollabEvents(spaceId, {
    onReaction: (event) => {
      if (event.workspaceId !== id) return;
      applySharedReactionEvent(
        spaceId,
        id,
        event.turnId,
        event.reactions,
        userId,
        event.chatId || shownId,
      );
    },
    onTyping: (event) => {
      if (event.workspaceId !== id) return;
      applySharedTypingEvent(spaceId, id, event.chatId, event.userId, event.active, userId);
    },
  });

  const reactionsByTurn = useSharedCollabStore((state) => state.reactionsByTurn);
  const typingKey = sharedTypingKey(id, chatKey);
  const typingByUser = useSharedCollabStore(
    (state) => state.typingByChat[typingKey] ?? noTypingByUser,
  );
  const [typingNow, setTypingNow] = useState(() => Date.now());
  useEffect(() => {
    const expiries = Object.values(typingByUser).filter((expiresAt) => expiresAt > Date.now());
    if (!expiries.length) return;
    const delay = Math.max(20, Math.min(...expiries) - Date.now() + 20);
    const timer = setTimeout(() => setTypingNow(Date.now()), delay);
    return () => clearTimeout(timer);
  }, [typingByUser]);

  const typingNames = useMemo(
    () =>
      Object.entries(typingByUser)
        .filter(([uid, expiresAt]) => uid !== userId && expiresAt > typingNow)
        .map(([uid]) => people.nameOf(uid)),
    [people, typingByUser, typingNow, userId],
  );
  const typingText = useMemo(() => typingLabel(typingNames), [typingNames]);

  // Debounced typing heartbeat sent to the server (never persisted in DB).
  const typingActiveRef = useRef(false);
  const lastTypingSentRef = useRef(0);
  const typingStopTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const sendTypingHeartbeat = useCallback(
    (active: boolean) => {
      if (typeof sharedWorkspacesAPI.typing !== "function") return;
      void sharedWorkspacesAPI.typing(spaceId, id, chatKey, active).catch(() => undefined);
    },
    [chatKey, id, spaceId],
  );

  const stopTyping = useCallback(() => {
    if (typingStopTimerRef.current) {
      clearTimeout(typingStopTimerRef.current);
      typingStopTimerRef.current = null;
    }
    if (!typingActiveRef.current) return;
    typingActiveRef.current = false;
    sendTypingHeartbeat(false);
  }, [sendTypingHeartbeat]);

  const notifyTyping = useCallback(
    (draftText: string) => {
      if (!draftText.trim()) {
        stopTyping();
        return;
      }
      const now = Date.now();
      if (!typingActiveRef.current || now - lastTypingSentRef.current >= typingRefreshMs) {
        typingActiveRef.current = true;
        lastTypingSentRef.current = now;
        sendTypingHeartbeat(true);
      }
      if (typingStopTimerRef.current) clearTimeout(typingStopTimerRef.current);
      typingStopTimerRef.current = setTimeout(stopTyping, typingIdleMs);
    },
    [sendTypingHeartbeat, stopTyping],
  );

  useEffect(() => stopTyping, [stopTyping]);

  const send = async (text: string, options?: SharedSendOptions): Promise<Sent> => {
    stopTyping();
    let uploadedIds: string[] = [];
    try {
      let attachmentIds: string[] | undefined;
      if (options?.files?.length) {
        const uploaded = await uploadSharedAttachments(spaceId, options.files);
        attachmentIds = uploaded.attachmentIds;
        uploadedIds = uploaded.uploadIds;
      }
      let to = chat && chat !== draft ? chat.id : "";
      if (!to) {
        to = draft?.id ?? firstId;
        const title = titleOf(text);
        await sharedWorkspacesAPI.startChat(spaceId, id, { id: to, title });
        const at = new Date().toISOString();
        keepSharedChat(id, { id: to, title, created_by: userId, created_at: at });
        setDraft(undefined);
        setPicked(to);
      }
      const turn = await sharedWorkspacesAPI.ask(spaceId, id, {
        id: crypto.randomUUID(),
        chat_id: to,
        text,
        engine_id: engineId,
        ...(attachmentIds?.length ? { attachment_ids: attachmentIds } : {}),
        ...(options?.replyToTurnId ? { reply_to_turn_id: options.replyToTurnId } : {}),
      });
      keepSharedTurn(id, turn);
      return "sent";
    } catch (error) {
      for (const uploadId of uploadedIds) {
        void spacesAPI.discardUnsentAttachment(spaceId, uploadId).catch(() => undefined);
      }
      if ((error as { code?: string } | null)?.code === "not_ready") {
        // The steps or the agent changed meanwhile. The list says what is left to do.
        void refreshSharedWorkspaces(spaceId).catch(() => undefined);
        return "not_ready";
      }
      notify({ tone: "error", message: errorText(error) });
      return "failed";
    }
  };

  const toggleReaction = useCallback(
    (turnId: string, emoji: string) => toggleSharedReaction(spaceId, id, turnId, emoji, userId),
    [id, spaceId, userId],
  );

  const turnByMessageId = useMemo(() => {
    const map = new Map<string, SharedTurn>();
    for (const view of views) {
      for (const msg of view.messages) map.set(msg.id, view.turn);
    }
    return map;
  }, [views]);

  const turnForIds = useCallback(
    (ids: { promptId?: string; answerId?: string }) =>
      (ids.promptId ? turnByMessageId.get(ids.promptId) : undefined) ??
      (ids.answerId ? turnByMessageId.get(ids.answerId) : undefined),
    [turnByMessageId],
  );

  const replyToTurn = useCallback(
    (scope: string, turn: SharedTurn, quote?: string) => {
      const textQuote = (quote ?? turn.text).trim();
      if (!textQuote) return;
      const authorName = turn.user_id === userId ? "You" : people.nameOf(turn.user_id);
      setSharedReplyTarget(id, chatKey, { turnId: turn.id, authorName, quote: textQuote });
      replyInChat([scope, "shared", chatKey], textQuote);
    },
    [chatKey, id, people, userId],
  );

  const loadOlder = useCallback(
    () => (shownId ? loadOlderTurns(spaceId, id, shownId) : Promise.resolve()),
    [id, shownId, spaceId],
  );

  return {
    ...known,
    chats,
    chat,
    /** What the open chat is kept under, also before it has a message. */
    chatKey,
    /** A chat whose messages are still on their way. */
    loading: !known.chatsLoaded || (shownId !== undefined && !known.turnsLoaded),
    pick: setPicked,
    newChat,
    views,
    conversation,
    answers,
    send,
    /** Reactions grouped by turn ID, kept live via Space events. */
    reactionsByTurn,
    toggleReaction,
    /** Names of teammates currently typing in this chat, and the formatted typing line. */
    typingNames,
    typingLabel: typingText,
    notifyTyping,
    stopTyping,
    /** Resolves a `SharedTurn` from `AgentConversationView`'s `afterTurn` message IDs. */
    turnForIds,
    /** Sets a structured reply target for a turn so `reply_to_turn_id` is saved on send. */
    replyToTurn,
    /** The agent of this chat works right now. */
    working: views.some((view) => view.live),
    /** This person's own agent asked something that only they can answer. */
    waitingForMe,
    loadOlder,
  };
}
