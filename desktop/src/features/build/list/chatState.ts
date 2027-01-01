import { useEffect, useRef, useState } from "react";
import type { ChatWorkMark } from "@misty/agent-kit/build/chats";
import type { PullRequestState } from "@misty/agent-kit/build/fixes";
import type { UnifiedSessionStatus } from "@features/agents/sessions";

/** Where a chat stands, in the order the list shows them. */
export const CHAT_STATES = ["attention", "ready", "working", "failed", "archived"] as const;
export type ChatState = (typeof CHAT_STATES)[number];

export const chatStateName: Record<ChatState, string> = {
  attention: "Needs attention",
  ready: "Ready",
  working: "In progress",
  failed: "Failed",
  archived: "Archived",
};

/** How long a new state has to last before the chat's row moves. */
export const STATE_HOLDS_MS = 5_000;

export type ChatSigns = {
  archived: boolean;
  status: UnifiedSessionStatus;
  /** The last turn this window saw failed. */
  failedHere: boolean;
  work?: ChatWorkMark;
  pull?: PullRequestState;
};

const pullNeedsOwner = (pull: PullRequestState | undefined) =>
  !!pull &&
  (pull.state === "open" || pull.state === "draft") &&
  (pull.conflicts || pull.checks === "failing" || pull.open_comments > 0);

const pullIsBusy = (pull: PullRequestState | undefined) =>
  !!pull && (pull.state === "open" || pull.state === "draft") && pull.checks === "pending";

export function chatStateOf({ archived, status, failedHere, work, pull }: ChatSigns): ChatState {
  if (archived) return "archived";
  // A turn under way says more than what the last one left behind.
  if (status === "working") return "working";
  if (failedHere || work?.failed) return "failed";
  if (
    status === "needs_you" ||
    work?.paused ||
    work?.goal === "blocked" ||
    work?.goal === "used_up"
  )
    return "attention";
  if (pullNeedsOwner(pull)) return "attention";
  if (work && (work.waits > 0 || work.loop || work.goal === "active")) return "working";
  if (pullIsBusy(pull)) return "working";
  return "ready";
}

/** Why a chat is where it is, in the few words a row has room for. */
export function chatStateReason({ work, pull }: ChatSigns): string | undefined {
  if (work?.paused) return "At its limit";
  if (work?.goal === "blocked") return "Goal blocked";
  if (work?.goal === "used_up") return "Goal out of tokens";
  if (!pull || (pull.state !== "open" && pull.state !== "draft")) return undefined;
  if (pull.conflicts) return "Conflicts";
  if (pull.checks === "failing") return "Checks failed";
  if (pull.open_comments > 0)
    return pull.open_comments === 1 ? "1 comment" : `${pull.open_comments} comments`;
  if (pull.checks === "pending") return "Checks running";
  return pull.ready ? "Can be merged" : undefined;
}

/**
 * The states with a pause in between: a row moves once a new state has lasted, so a chat that only passes through one
 * doesn't jump about. A chat that is new here, and one its owner archives or restores, moves at once.
 */
export function useSettledStates(
  now: Readonly<Record<string, ChatState>>,
): Readonly<Record<string, ChatState>> {
  const [shown, setShown] = useState(now);
  const kept = useRef(now);
  const waiting = useRef(new Map<string, { state: ChatState; since: number }>());

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = () => {
      const time = Date.now();
      const before = kept.current;
      const after: Record<string, ChatState> = {};
      let changed = Object.keys(before).length !== Object.keys(now).length;
      let next = Infinity;
      for (const [id, state] of Object.entries(now)) {
        const last = before[id];
        if (last === state) {
          waiting.current.delete(id);
          after[id] = state;
          continue;
        }
        const known = waiting.current.get(id);
        const since = known?.state === state ? known.since : time;
        const left = since + STATE_HOLDS_MS - time;
        if (last === undefined || last === "archived" || state === "archived" || left <= 0) {
          waiting.current.delete(id);
          after[id] = state;
          changed = true;
        } else {
          waiting.current.set(id, { state, since });
          after[id] = last;
          next = Math.min(next, left);
        }
      }
      for (const id of waiting.current.keys()) if (!(id in now)) waiting.current.delete(id);
      if (changed) {
        kept.current = after;
        setShown(after);
      }
      if (next !== Infinity) timer = setTimeout(look, Math.max(50, next));
    };
    look();
    return () => clearTimeout(timer);
  }, [now]);

  return shown;
}
