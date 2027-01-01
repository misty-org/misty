import { useCallback, useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import {
  loopState,
  setLoop,
  stopLoop,
  type ChatLoop,
  type LoopSetup,
} from "@misty/agent-kit/build/chats";
import { loopPace, type LoopCommand } from "@misty/agent-kit/composer/chatCommands";
import { followChatWork } from "@features/agents/transcript";
import { errorText } from "@shared/lib/format";

interface LoopDialogState {
  /** The chat whose loop is being set, and the prompt its box already held. */
  open: { conversationId: string; prompt: string; started?: () => void } | null;
  /** Counts what was changed from here, so the bar of a chat on another computer reads again. */
  changes: number;
}

export const useLoopDialog = create<LoopDialogState>(() => ({ open: null, changes: 0 }));

/** `started` hears that the loop runs, so the prompt can leave the box it came from. */
export const openLoopDialog = (conversationId: string, prompt = "", started?: () => void) =>
  useLoopDialog.setState({ open: { conversationId, prompt, started } });

const changed = () => useLoopDialog.setState((state) => ({ changes: state.changes + 1 }));

const clock = (seconds: number) =>
  new Date(seconds * 1000).toLocaleString(undefined, {
    weekday: "short",
    hour: "numeric",
    minute: "2-digit",
  });

/** "every 10 minutes, until Fri 18:00" */
export const loopWords = (loop: ChatLoop) =>
  `${loopPace(loop.every_minutes)}, until ${clock(loop.until)}`;

export async function startLoop(
  conversationId: string,
  hostId: string | undefined,
  loop: LoopSetup,
  send: (text: string) => void,
): Promise<void> {
  const work = await setLoop(conversationId, loop, hostId);
  changed();
  // A chat with no turn yet starts with the person's own message.
  if (work.first_message) send(work.first_message);
  if (work.loop) notify({ message: `Repeats ${loopWords(work.loop)}` });
}

export async function endLoop(
  conversationId: string,
  hostId: string | undefined,
  loop: ChatLoop | null,
  send: (text: string) => void,
): Promise<void> {
  await stopLoop(conversationId, hostId);
  changed();
  notify({
    message: loop ? "Loop stopped" : "Nothing repeats in this chat",
    action: loop
      ? {
          label: "Undo",
          onSelect: () => {
            const { prompt, every_minutes, until } = loop;
            void startLoop(conversationId, hostId, { prompt, every_minutes, until }, send).catch(
              tellError,
            );
          },
        }
      : undefined,
  });
}

const tellError = (cause: unknown) => notify({ tone: "error", message: errorText(cause) });

/** Does what `/loop` asks, and says whether it worked, so the words can stay in the box. */
export async function runLoopCommand(
  conversationId: string,
  hostId: string | undefined,
  command: LoopCommand,
  send: (text: string) => void,
): Promise<boolean> {
  if (command.kind === "open") {
    openLoopDialog(conversationId, command.prompt);
    return true;
  }
  try {
    if (command.kind === "stop") {
      const loop = await loopState(conversationId, hostId);
      await endLoop(conversationId, hostId, loop?.state === "running" ? loop : null, send);
    } else {
      const { prompt, everyMinutes } = command;
      await startLoop(
        conversationId,
        hostId,
        { prompt, every_minutes: everyMinutes, until: null },
        send,
      );
    }
    return true;
  } catch (cause) {
    tellError(cause);
    return false;
  }
}

/** How often a loop on another computer is read again, as nothing here says it changed. */
const readEveryMs = 15_000;

/** The loop of one chat, kept up to date while the chat is on screen. */
export function useChatLoop(conversationId: string, hostId: string | undefined, working: boolean) {
  const [loop, setShown] = useState<ChatLoop | null>(null);
  const changes = useLoopDialog((state) => state.changes);
  const newest = useRef(0);
  const read = useCallback(async () => {
    const mine = ++newest.current;
    try {
      const next = await loopState(conversationId, hostId);
      if (mine === newest.current) setShown(next);
    } catch {
      // The computer can't be asked right now. What it said last stays.
    }
  }, [conversationId, hostId]);
  useEffect(() => {
    setShown(null);
    const stop = followChatWork(conversationId, () => void read());
    return () => {
      newest.current += 1;
      stop();
    };
  }, [conversationId, read]);
  useEffect(() => void read(), [changes, read, working]);
  const running = loop?.state === "running";
  useEffect(() => {
    if (!hostId || !running) return;
    const timer = window.setInterval(() => void read(), readEveryMs);
    return () => window.clearInterval(timer);
  }, [hostId, read, running]);
  return loop;
}
