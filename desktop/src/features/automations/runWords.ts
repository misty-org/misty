import type { ItemTone } from "@misty-ui/desktop";
import type { BlockLog, RunStatus, RunTrigger } from "@misty/agent-kit/workflows";

export const statusWords: Record<RunStatus, string> = {
  running: "Running",
  waiting: "Waiting for you",
  done: "Done",
  failed: "Failed",
  cancelled: "Stopped",
};

export const statusTones: Record<RunStatus, ItemTone | undefined> = {
  running: "blue",
  waiting: "amber",
  done: "green",
  failed: "red",
  cancelled: undefined,
};

export const triggerWords: Record<RunTrigger, string> = {
  manual: "By hand",
  schedule: "Schedule",
  chat: "Chat",
  workflow: "Workflow",
  github: "GitHub",
  linear: "Linear",
  slack: "Slack",
  sentry: "Sentry",
  finished: "Finished chat",
};

/** How a run stands. One that waits for an agent in a chat, or for a time, doesn't wait for the person. */
export function runState(run: { status: RunStatus; asks?: number; chats?: readonly string[] }): {
  words: string;
  tone: ItemTone | undefined;
} {
  if (run.status === "waiting" && run.asks === 0)
    return run.chats?.length
      ? { words: "Working in a chat", tone: "blue" }
      : { words: "Waiting", tone: undefined };
  return { words: statusWords[run.status], tone: statusTones[run.status] };
}

export function tookText(from: number, to: number | null | undefined): string {
  if (!to) return "";
  const ms = Math.max(0, to - from);
  if (ms < 1000) return `${ms} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
  const minutes = Math.floor(ms / 60_000);
  if (minutes < 60) return `${minutes} min ${Math.round((ms % 60_000) / 1000)} s`;
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

export const atText = (at: number): string =>
  new Date(at).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

/** How deep in loops a step ran, and which turn, read from its key (`loop.2/block`). */
export function turnOf(step: BlockLog): { depth: number; turn: string } {
  const parts = step.key.split("/").slice(0, -1);
  const last = parts.at(-1)?.split(".").at(-1);
  return { depth: parts.length, turn: last === undefined ? "" : `Turn ${Number(last) + 1}` };
}

/** The mark of each state a block can be in. */
export const stepMarks = {
  running: "working",
  waiting: "waiting",
  done: "done",
  failed: "failed",
} as const;
