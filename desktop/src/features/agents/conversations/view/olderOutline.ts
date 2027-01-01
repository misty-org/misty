import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { conversationTurns } from "@misty/agent-kit/conversation/conversationTurns";
import { errorText } from "@shared/lib/format";

/** The part of a chat that isn't on screen yet. Keep it the same between renders. */
export interface OlderMessages {
  hasOlder: boolean;
  /** Puts the page before the first message on screen. */
  load(): Promise<void>;
  /** Reads the page before a turn without showing it. With no turn, the page before the first one on screen. */
  read(
    before?: string,
  ): Promise<{ messages: GlobalAiMessage[]; before?: string; hasOlder: boolean }>;
}

/**
 * The turns of a chat that aren't loaded, for its outline. They are read once the outline opens,
 * page by page, and choosing one loads the chat back to it.
 */
export function useOlderOutline(
  conversationId: string | undefined,
  messages: readonly GlobalAiMessage[] | undefined,
  older: OlderMessages | undefined,
  jumpToMessage: (id: string) => void,
) {
  const [read, setRead] = useState<{ id?: string; messages: GlobalAiMessage[] }>({ messages: [] });
  const [reading, setReading] = useState(false);
  const [target, setTarget] = useState<string>();
  const [step, setStep] = useState(0);
  const chat = useRef(conversationId);
  const progress = useRef<{ before?: string; done: boolean; busy: boolean }>({
    done: false,
    busy: false,
  });
  const loading = useRef(false);
  const firstBefore = useRef<string | undefined>(undefined);

  useEffect(() => {
    chat.current = conversationId;
    progress.current = { done: false, busy: false };
    loading.current = false;
    setRead({ id: conversationId, messages: [] });
    setReading(false);
    setTarget(undefined);
    return () => {
      chat.current = undefined;
    };
  }, [conversationId]);

  const open = useCallback(() => {
    const state = progress.current;
    if (!older?.hasOlder || state.done || state.busy) return;
    state.busy = true;
    setReading(true);
    void (async () => {
      while (!state.done) {
        const page = await older.read(state.before);
        if (progress.current !== state) return;
        // A page that goes no further back would be read forever.
        state.done = !page.hasOlder || !page.before || page.before === state.before;
        state.before = page.before;
        setRead((all) => ({ ...all, messages: [...page.messages, ...all.messages] }));
      }
    })()
      .catch((error: unknown) => {
        if (progress.current === state) notify({ tone: "error", message: errorText(error) });
      })
      .finally(() => {
        state.busy = false;
        if (progress.current === state) setReading(false);
      });
  }, [older]);

  const turns = useMemo(() => {
    if (!older?.hasOlder || read.id !== conversationId || !read.messages.length) return [];
    // What was loaded since is in the chat itself now.
    const loaded = new Set(messages?.map(({ id }) => id));
    return conversationTurns(read.messages.filter(({ id }) => !loaded.has(id)));
  }, [conversationId, messages, older?.hasOlder, read]);

  useEffect(() => {
    if (!target || loading.current) return;
    if (messages?.some(({ id }) => id === target)) {
      setTarget(undefined);
      jumpToMessage(target);
      return;
    }
    const first = messages?.[0]?.id;
    if (!older?.hasOlder || firstBefore.current === first) {
      setTarget(undefined);
      notify({ tone: "error", message: "Couldn’t load that part of the chat." });
      return;
    }
    firstBefore.current = first;
    loading.current = true;
    const from = chat.current;
    void older
      .load()
      .catch((error: unknown) => {
        if (chat.current !== from) return;
        setTarget(undefined);
        notify({ tone: "error", message: errorText(error) });
      })
      .finally(() => {
        if (chat.current !== from) return;
        loading.current = false;
        setStep((count) => count + 1);
      });
  }, [jumpToMessage, messages, older, step, target]);

  const goTo = useCallback((id: string) => {
    firstBefore.current = undefined;
    setTarget(id);
  }, []);

  return { turns, open, goTo, busy: reading || target !== undefined };
}
