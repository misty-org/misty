import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { useWorkspaceViewShownWatch } from "@app/windows";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";

/** The last message of a chat the person saw. */
interface ReadPosition {
  id: string;
  at: string;
  /** It was still being written. */
  live?: true;
}

const positions = createDeviceSettingMap<ReadPosition>({
  scope: "agents.chat-read.v1",
  normalize: (stored) => {
    const { id, at, live } = (stored ?? {}) as Partial<ReadPosition>;
    if (typeof id !== "string" || typeof at !== "string") return undefined;
    return live === true ? { id, at, live } : { id, at };
  },
  limit: 500,
});

const isLive = (message: GlobalAiMessage) =>
  message.state === "pending" || message.state === "streaming";
const isOwn = (message: GlobalAiMessage) =>
  message.role === "user" && message.source !== "by_itself" && message.author?.mine !== false;
const time = (at: string) => Date.parse(at) || 0;

/** One absence: what was seen before it, and when the person came back. */
export interface Absence {
  seen: ReadPosition;
  back: number;
  /** The reply that was being written then ended while nobody looked. */
  ended: boolean;
}

/** The first message that came while the person was away. */
export function firstUnseen(
  messages: readonly GlobalAiMessage[],
  { seen, back, ended }: Absence,
): string | undefined {
  const at = messages.findIndex(({ id }) => id === seen.id);
  if (at >= 0 && ended) return seen.id;
  // The last one seen may be on a page that isn't loaded.
  const later =
    at >= 0
      ? messages.slice(at + 1)
      : messages.filter(({ createdAt }) => time(createdAt) > time(seen.at));
  const first = later.find((message) => !isOwn(message));
  return first && time(first.createdAt) <= back ? first.id : undefined;
}

function useWindowAttended() {
  const [attended, setAttended] = useState(() => !document.hidden && document.hasFocus());
  useEffect(() => {
    const look = () => setAttended(!document.hidden && document.hasFocus());
    look();
    window.addEventListener("focus", look);
    window.addEventListener("blur", look);
    document.addEventListener("visibilitychange", look);
    return () => {
      window.removeEventListener("focus", look);
      window.removeEventListener("blur", look);
      document.removeEventListener("visibilitychange", look);
    };
  }, []);
  return attended;
}

/** The newest absence, and the one before it: coming back to nothing new leaves the line where it was. */
function createAbsences() {
  let all: readonly Absence[] = [];
  const listeners = new Set<() => void>();
  return {
    all: () => all,
    set(next: readonly Absence[]) {
      all = next;
      for (const listener of listeners) listener();
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

/**
 * The message the "New" line stands above, and it stays there until the chat is left. How far the
 * person read is kept on this computer, so the line is right after a restart too.
 *
 * Coming to a chat and leaving it only draws it again when that moves the line.
 */
export function useNewLine(
  conversationId: string | undefined,
  messages: readonly GlobalAiMessage[] | undefined,
): string | undefined {
  const view = useWorkspaceViewShownWatch();
  const attended = useWindowAttended();
  const [ready, setReady] = useState(false);
  const [absences] = useState(createAbsences);
  const visit = useRef<{ id: string; back: number; settled: boolean } | null>(null);
  const written = useRef("");

  useEffect(() => {
    let gone = false;
    void positions.ready().then(() => {
      if (!gone) setReady(true);
    });
    return () => {
      gone = true;
    };
  }, []);

  useEffect(() => {
    const leave = () => {
      visit.current = null;
      absences.set([]);
    };
    leave();
    return view.watch(leave);
  }, [absences, conversationId, view]);

  useEffect(() => {
    const look = () => {
      if (!view.now() || !attended || !conversationId) {
        visit.current = null;
        return;
      }
      if (visit.current?.id !== conversationId)
        visit.current = { id: conversationId, back: Date.now(), settled: false };
      const last = messages?.at(-1);
      if (!ready || !messages || !last) return;
      if (!visit.current.settled) {
        visit.current.settled = true;
        written.current = "";
        const seen = positions.get(conversationId);
        if (seen) {
          const before = messages.find(({ id }) => id === seen.id);
          const now: Absence = {
            seen,
            back: visit.current.back,
            ended: Boolean(seen.live && before && !isLive(before)),
          };
          const earlier = absences.all().filter((one) => firstUnseen(messages, one));
          absences.set([now, ...earlier.slice(0, 1)]);
        }
      }
      const live = isLive(last);
      const position = `${last.id}\0${live}`;
      if (written.current === position) return;
      written.current = position;
      positions.set(
        conversationId,
        live ? { id: last.id, at: last.createdAt, live } : { id: last.id, at: last.createdAt },
      );
    };
    look();
    return view.watch(look);
  }, [absences, attended, conversationId, messages, ready, view]);

  return useSyncExternalStore(absences.subscribe, () => {
    for (const absence of absences.all()) {
      const id = firstUnseen(messages ?? [], absence);
      if (id) return id;
    }
    return undefined;
  });
}
