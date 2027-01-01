import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { listSwarms, COORDINATOR, type ListedSwarm } from "@misty/agent-kit/build/swarms";
import { accountResets } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { followBuild } from "@api/native/build";
import { hasTauriInternals } from "@shared/platform/tauri";
import type { BuildThread } from "@features/build/buildThreads";
import { chatHost } from "@features/build/list/chatFacts";
import { tellFailure } from "@features/build/review/useReview";
import { errorText } from "@shared/lib/format";

/** Where a swarm is: the account ID of its computer, null for this one, and its own ID. */
export interface SwarmPlace {
  host: string | null;
  swarm: string;
}

interface Listed {
  swarms?: ListedSwarm[];
}

const HERE = "here";
const HERE_EVERY = 30_000;
const THERE_EVERY = 12_000;
/** A swarm at work changes often, and one answer is enough for all of it. */
const SETTLE = 250;

const useStore = create<Record<string, Listed>>(() => ({}));
const watched = new Map<string, { users: number; stop(): void; read(): Promise<void> }>();

accountResets.listen(() => {
  useStore.setState({}, true);
  for (const { read } of watched.values()) void read();
});

function watch(host: string | null) {
  const key = host ?? HERE;
  let over = false;
  let reading: Promise<void> | null = null;
  let again = false;
  let soon: number | undefined;
  let unlisten: (() => void) | undefined;
  const read = (): Promise<void> => {
    if (reading) {
      again = true;
      return reading;
    }
    reading = listSwarms(host)
      .then(
        (swarms) => {
          if (over) return;
          const prev = useStore.getState()[key]?.swarms;
          if (prev && JSON.stringify(prev) === JSON.stringify(swarms)) return;
          useStore.setState({ [key]: { swarms } });
        },
        // It is out of reach, or older than swarms are. What it said before stays in sight.
        () => undefined,
      )
      .finally(() => {
        reading = null;
        if (again && !over) {
          again = false;
          void read();
        }
      });
    return reading;
  };
  void read();
  const timer = window.setInterval(
    () => {
      if (document.visibilityState === "visible") void read();
    },
    host ? THERE_EVERY : HERE_EVERY,
  );
  if (!host)
    void followBuild("swarms", () => {
      window.clearTimeout(soon);
      soon = window.setTimeout(() => void read(), SETTLE);
    })
      .then((stop) => {
        if (over) stop();
        else unlisten = stop;
      })
      .catch(() => undefined);
  return {
    read,
    stop() {
      over = true;
      window.clearInterval(timer);
      window.clearTimeout(soon);
      unlisten?.();
    },
  };
}

/** The swarms on one computer, null for this one. Left out, nothing is asked, as for a computer that is offline. */
export function useSwarms(host: string | null | undefined): readonly ListedSwarm[] | undefined {
  const known = useStore((state) => (host === undefined ? undefined : state[host ?? HERE]?.swarms));
  useEffect(() => {
    if (host === undefined || (host === null && !hasTauriInternals())) return;
    const key = host ?? HERE;
    let entry = watched.get(key);
    if (!entry) {
      entry = { users: 0, ...watch(host) };
      watched.set(key, entry);
    }
    entry.users += 1;
    const mine = entry;
    return () => {
      mine.users -= 1;
      if (mine.users > 0) return;
      mine.stop();
      if (watched.get(key) === mine) watched.delete(key);
    };
  }, [host]);
  return known;
}

/** Reads the list again now, after something was changed from here. */
export const readSwarms = (host: string | null): Promise<void> =>
  watched.get(host ?? HERE)?.read() ?? Promise.resolve();

export interface ChatSwarm extends SwarmPlace {
  brief: ListedSwarm;
  /** The chat's own part, or the coordinator. */
  part: string;
}

export function swarmOfChat(
  swarms: readonly ListedSwarm[] | undefined,
  conversation: string,
  host: string | null,
): ChatSwarm | null {
  for (const brief of swarms ?? []) {
    if (brief.state === "apart") continue;
    if (brief.coordinator === conversation)
      return { host, swarm: brief.id, brief, part: COORDINATOR };
    const chat = brief.chats.find(([of]) => of === conversation);
    if (chat) return { host, swarm: brief.id, brief, part: chat[1] };
  }
  return null;
}

/** The swarm a chat belongs to, if any. */
export function useChatSwarm(
  conversation: string,
  host: string | null | undefined,
): ChatSwarm | null {
  const swarms = useSwarms(host);
  return useMemo(
    () => (host === undefined ? null : swarmOfChat(swarms, conversation, host)),
    [conversation, host, swarms],
  );
}

/** Reads something now and every `every` milliseconds while the window is in sight. A null `key` reads nothing. */
function useRepeatedRead<T>(key: string | null, read: () => Promise<T>, every: number) {
  const [answer, setAnswer] = useState<{ key: string; data?: T; error?: string }>();
  const latest = useRef({ key, read });
  latest.current = { key, read };
  const busy = useRef<string | null>(null);

  const refresh = useCallback(async () => {
    const { key: asked, read: ask } = latest.current;
    if (asked === null || busy.current === asked) return;
    busy.current = asked;
    try {
      const data = await ask();
      if (latest.current.key === asked) setAnswer({ key: asked, data });
    } catch (error) {
      if (latest.current.key === asked)
        setAnswer((before) => ({
          key: asked,
          data: before?.key === asked ? before.data : undefined,
          error: errorText(error),
        }));
    } finally {
      if (busy.current === asked) busy.current = null;
    }
  }, []);

  useEffect(() => {
    if (key === null) return;
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, every);
    return () => window.clearInterval(timer);
  }, [every, key, refresh]);

  // While nothing is asked, such as behind another tool, the last answer stays.
  const current = answer && (key === null || answer.key === key) ? answer : undefined;
  return { data: current?.data, error: current?.error, refresh };
}

/** Reads something about one swarm, and again whenever that swarm changes. A null `what` reads nothing. */
export function useSwarmRead<T>(place: SwarmPlace, what: string | null, read: () => Promise<T>) {
  const { host, swarm } = place;
  const answer = useRepeatedRead(
    what === null ? null : `${what} ${host} ${swarm}`,
    read,
    host ? 5_000 : 10_000,
  );
  const { refresh } = answer;
  const on = what !== null;
  useEffect(() => {
    if (!on || host) return;
    let over = false;
    let soon: number | undefined;
    let stop: (() => void) | undefined;
    void followBuild("swarms", (event) => {
      if (event.swarm && event.swarm !== swarm) return;
      window.clearTimeout(soon);
      soon = window.setTimeout(() => void refresh(), SETTLE);
    })
      .then((unlisten) => {
        if (over) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => {
      over = true;
      window.clearTimeout(soon);
      stop?.();
    };
  }, [host, on, refresh, swarm]);
  return answer;
}

export interface SwarmDone {
  message: string;
  undo?(): Promise<unknown>;
  /** A notice with the same ID takes the place of the one before. */
  id?: string;
}

/** Changes a swarm, one thing after the other. It says what went wrong, and offers to undo what can be undone. */
export function useSwarmAction(host: string | null, after?: () => unknown) {
  const [open, setOpen] = useState(0);
  const last = useRef<Promise<unknown>>(Promise.resolve());
  const latest = useRef(after);
  latest.current = after;
  const act = useCallback(
    async (work: () => Promise<unknown>, done?: SwarmDone): Promise<boolean> => {
      const tell = () => {
        latest.current?.();
        void readSwarms(host);
      };
      setOpen((count) => count + 1);
      const mine = last.current.then(work);
      last.current = mine.catch(() => undefined);
      try {
        await mine;
      } catch (error) {
        tellFailure(error);
        return false;
      } finally {
        setOpen((count) => count - 1);
      }
      tell();
      if (done) {
        const { undo } = done;
        notify({
          id: done.id,
          message: done.message,
          action: undo
            ? { label: "Undo", onSelect: () => void undo().then(tell, tellFailure) }
            : undefined,
        });
      }
      return true;
    },
    [host],
  );
  return { busy: open > 0, act };
}

const SAVE_AFTER = 800;

/** A text that saves itself shortly after the last key, when its field is left, and when it goes away. */
export function useSavedText(value: string, save: (text: string, before: string) => void) {
  const [text, setText] = useState(value);
  const unsaved = useRef<string | null>(null);
  const kept = useRef(value);
  const latest = useRef(save);
  latest.current = save;

  // It was changed somewhere else, and nothing here waits to be saved.
  useEffect(() => {
    if (unsaved.current !== null) return;
    kept.current = value;
    setText(value);
  }, [value]);

  const flush = useCallback(() => {
    const next = unsaved.current;
    unsaved.current = null;
    if (next === null || next === kept.current) return;
    const before = kept.current;
    kept.current = next;
    latest.current(next, before);
  }, []);
  useEffect(() => {
    if (unsaved.current === null) return;
    const timer = window.setTimeout(flush, SAVE_AFTER);
    return () => window.clearTimeout(timer);
  }, [flush, text]);
  useEffect(() => flush, [flush]);

  return {
    value: text,
    onChange: (event: { target: { value: string } }) => {
      unsaved.current = event.target.value;
      setText(event.target.value);
    },
    onBlur: flush,
  };
}

/** Whether a chat has the Swarm tool beside it. */
export const useInSwarm = (thread: BuildThread): boolean =>
  useChatSwarm(thread.id, chatHost(thread, useCurrentDeviceId())) !== null;
