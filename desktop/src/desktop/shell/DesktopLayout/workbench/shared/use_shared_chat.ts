import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { skippedAnswer } from "@misty/work/turns/question_answers";
import { sendHostRequest } from "@/features/account";
import { baseTurnItems, seedTurnItems, type TurnAnswers } from "@/features/agents/transcript";
import { errorText } from "@/shared/lib/format";
import type { SharedChat, SharedTurn, SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import { sharedHere } from "./shared_native";
import type { SpacePeople } from "./shared_people";
import { keepSharedChat, keepSharedTurn, loadOlderTurns } from "./shared_store";
import { sharedConversation, turnWaits, type SharedTurnView } from "./shared_transcript";
import { refreshSharedWorkspaces, useOpenSharedWorkspace } from "./use_shared_workspaces";

const titleLength = 60;
const noConversation = { views: [] as SharedTurnView[], conversation: undefined };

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

/** Questions of an agent go to the person whose turn it is, from this computer or another of theirs. */
export function answersFor(
  views: readonly SharedTurnView[],
  userId: string,
  deviceId: string | null,
): TurnAnswers {
  const turnOf = (runId: string) => views.find((view) => view.runId === runId)?.turn;
  const mine = (runId: string) => {
    const turn = turnOf(runId);
    return turn?.user_id === userId && turn.state === "running" && Boolean(turn.device_id);
  };
  const asked = (runId: string) => {
    const turn = turnOf(runId);
    if (!turn || !mine(runId)) throw new Error("Only the person whose turn it is can answer.");
    return turn;
  };
  const isHere = (turn: SharedTurn) => Boolean(deviceId) && turn.device_id === deviceId;
  return {
    mayAnswer: mine,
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
      const turn = asked(runId);
      if (isHere(turn)) {
        await sharedHere.answer(turn.id, requestId, answers);
        return;
      }
      await sendHostRequest(turn.device_id, "remote.turn.answer", {
        session: `shared-turn-${turn.id}`,
        request_id: requestId,
        answer: answers ? { kind: "input", answer: answers } : skippedAnswer(turn.engine_id),
      });
    },
    decidePlan: () =>
      Promise.reject(new Error("Say what to do with this plan in your next message.")),
  };
}

/** Whether a message went out, or why not: this person still has steps to do, or it just failed. */
export type Sent = "sent" | "not_ready" | "failed";

/** One shared chat: its messages, what runs and waits, and sending to it. */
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
  const answers = useMemo(() => answersFor(views, userId, deviceId), [deviceId, userId, views]);

  const send = async (text: string): Promise<Sent> => {
    try {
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
      });
      keepSharedTurn(id, turn);
      return "sent";
    } catch (error) {
      if ((error as { code?: string } | null)?.code === "not_ready") {
        // The steps or the agent changed meanwhile. The list says what is left to do.
        void refreshSharedWorkspaces(spaceId).catch(() => undefined);
        return "not_ready";
      }
      notify({ tone: "error", message: errorText(error) });
      return "failed";
    }
  };

  const shownId = chat && chat !== draft ? chat.id : undefined;
  const loadOlder = useCallback(
    () => (shownId ? loadOlderTurns(spaceId, id, shownId) : Promise.resolve()),
    [id, shownId, spaceId],
  );
  return {
    ...known,
    chats,
    chat,
    /** What the open chat is kept under, also before it has a message. */
    chatKey: chat?.id ?? firstId,
    /** A chat whose messages are still on their way. */
    loading: !known.chatsLoaded || (shownId !== undefined && !known.turnsLoaded),
    pick: setPicked,
    newChat,
    views,
    conversation,
    answers,
    send,
    /** The agent of this chat works right now. */
    working: views.some((view) => view.live),
    /** This person's own agent asked something that only they can answer. */
    waitingForMe,
    loadOlder,
  };
}
