import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { chatWorkMarks, type ChatWorkMark } from "@misty/work/build/chats";
import { pullRequestStates, type PullRequestState } from "@misty/work/build/fixes";
import { followBuild } from "@/native/build";
import { useHostsStore, useRemoteDevicesStore } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  resolveBuildThreadHostState,
  useBuildThreads,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";

/** What the computers say about the chats in the list, by chat. */
export const useChatFacts = create<{
  pulls: Readonly<Record<string, PullRequestState>>;
  work: Readonly<Record<string, ChatWorkMark>>;
}>(() => ({ pulls: {}, work: {} }));

/** The computers are asked again this often, for what no event tells. */
const LOOK_EVERY_MS = 60_000;
const WORK_AT_ONCE = 500;

type Computer = Parameters<typeof resolveBuildThreadHostState>[2][number];

/** The other computer a chat works on, or null for this one. It is undefined while that computer can't be reached. */
export function chatHost(
  thread: BuildThread,
  currentDeviceId: string | null,
): string | null | undefined {
  const devices = new Map<string, Computer>();
  for (const device of useHostsStore.getState().devices) devices.set(device.id, device);
  for (const device of useRemoteDevicesStore.getState().devices)
    devices.set(device.id, { ...devices.get(device.id), ...device });
  const host = resolveBuildThreadHostState(thread, currentDeviceId, [...devices.values()]);
  if (!host.isRemote) return null;
  return host.offline ? undefined : host.hostDeviceId;
}

/** Puts the answers for these chats in place of what was known about them. */
function keep<T>(
  known: Readonly<Record<string, T>>,
  asked: readonly string[],
  answers: Readonly<Record<string, T>>,
): Readonly<Record<string, T>> {
  const next: Record<string, T> = { ...known };
  let changed = false;
  for (const id of asked) {
    const answer = answers[id];
    if (JSON.stringify(answer) === JSON.stringify(known[id])) continue;
    changed = true;
    if (answer === undefined) delete next[id];
    else next[id] = answer;
  }
  return changed ? next : known;
}

async function look(ids: readonly string[], host: string | null, what: "all" | "work" | "pulls") {
  const pulls = async () => {
    const answers = await pullRequestStates(ids, host);
    useChatFacts.setState((state) => {
      const next = keep(state.pulls, ids, answers);
      return next === state.pulls ? state : { pulls: next };
    });
  };
  const work = async () => {
    for (let at = 0; at < ids.length; at += WORK_AT_ONCE) {
      const some = ids.slice(at, at + WORK_AT_ONCE);
      const answers = await chatWorkMarks(some, host);
      useChatFacts.setState((state) => {
        const next = keep(state.work, some, answers);
        return next === state.work ? state : { work: next };
      });
    }
  };
  // A computer that can't answer leaves the last known state in place.
  await Promise.allSettled([what === "work" ? null : pulls(), what === "pulls" ? null : work()]);
}

/** Asks about one chat now, after something was done to its pull request. */
export const lookAtChat = (id: string, host: string | null) => look([id], host, "all");

/** Keeps `useChatFacts` up to date while the app is open. Mounted once in a window. */
export function useChatFactsWatch(scope: string): void {
  const threads = useBuildThreads(scope);
  const currentDeviceId = useCurrentDeviceId();
  const key = useMemo(
    () =>
      threads
        .filter((thread) => thread.started)
        .map((thread) => thread.id)
        .sort()
        .join("\n"),
    [threads],
  );

  useEffect(() => {
    if (!hasTauriInternals() || !key) return;
    const ids = new Set(key.split("\n"));
    const byHost = () => {
      const hosts = new Map<string | null, string[]>();
      for (const thread of threads) {
        if (!ids.has(thread.id)) continue;
        const host = chatHost(thread, currentDeviceId);
        if (host === undefined) continue;
        hosts.set(host, [...(hosts.get(host) ?? []), thread.id]);
      }
      return hosts;
    };
    const everything = () => {
      if (document.visibilityState === "hidden") return;
      for (const [host, chats] of byHost()) void look(chats, host, "all");
    };
    const here = (what: "work" | "pulls") => {
      const chats = byHost().get(null);
      if (chats) void look(chats, null, what);
    };

    let stopped = false;
    const stops: (() => void)[] = [];
    const follow = (area: "chats" | "fixes", what: "work" | "pulls") => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      stops.push(() => clearTimeout(timer));
      void followBuild(area, () => {
        // Several things often change together, and one look tells them all.
        clearTimeout(timer);
        timer = setTimeout(() => here(what), 300);
      })
        .then((stop) => (stopped ? stop() : stops.push(stop)))
        .catch(() => undefined);
    };
    follow("chats", "work");
    follow("fixes", "pulls");
    everything();
    const timer = setInterval(everything, LOOK_EVERY_MS);
    window.addEventListener("focus", everything);
    return () => {
      stopped = true;
      clearInterval(timer);
      window.removeEventListener("focus", everything);
      for (const stop of stops) stop();
    };
    // `key` says which chats there are. A new title or time is no reason to ask again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [currentDeviceId, key]);
}
