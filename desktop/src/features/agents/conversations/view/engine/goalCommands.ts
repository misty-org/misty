import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import type { GoalCommand } from "@misty/agent-kit/composer/chatCommands";
import { errorText } from "@shared/lib/format";
import type { GoalSource, GoalStatus, GoalView } from "./goalSource";

interface GoalDialogState {
  openFor: string | null;
  open(conversationId: string): void;
  close(): void;
}

export const useGoalDialogStore = create<GoalDialogState>((set) => ({
  openFor: null,
  open: (conversationId) => set({ openFor: conversationId }),
  close: () => set({ openFor: null }),
}));

export function openGoalDialog(conversationId: string): void {
  if (conversationId) useGoalDialogStore.getState().open(conversationId);
}

// The panel over the box follows this computer's changes by itself. A chat of another computer has none to follow.
const readers = new Map<string, () => void>();

export function onGoalCommand(conversationId: string, read: () => void): () => void {
  readers.set(conversationId, read);
  return () => {
    if (readers.get(conversationId) === read) readers.delete(conversationId);
  };
}

const done: Record<Exclude<GoalCommand["kind"], "open">, string> = {
  set: "Goal set",
  pause: "Goal paused",
  resume: "Goal resumed",
  clear: "Goal cleared",
};

/** Does what `/goal` asks. `send` gives the agent the first message of a goal in a quiet chat. */
export async function runGoalCommand(
  conversationId: string,
  source: GoalSource,
  command: GoalCommand,
  send: (text: string) => void,
): Promise<boolean> {
  if (command.kind === "open") {
    openGoalDialog(conversationId);
    return true;
  }
  try {
    if (command.kind === "set") {
      const { first } = await source.set(command.objective, null);
      if (first) send(first);
    } else {
      await source[command.kind]();
    }
    readers.get(conversationId)?.();
    notify({ message: done[command.kind] });
    return true;
  } catch (cause) {
    notify({ tone: "error", message: errorText(cause) });
    return false;
  }
}

export const goalStatusLabel: Record<GoalStatus, string> = {
  active: "Active",
  waiting: "Waiting",
  paused: "Paused",
  blocked: "Blocked",
  usage: "Usage limit",
  budget: "Budget limit",
  complete: "Complete",
  unknown: "Unknown",
};

export const goalStatusTone: Record<GoalStatus, "blue" | "green" | "amber" | "red" | undefined> = {
  active: "blue",
  waiting: undefined,
  complete: "green",
  blocked: "amber",
  usage: "amber",
  budget: "amber",
  paused: undefined,
  unknown: undefined,
};

export function formatTokenCount(count: number): string {
  const safe = Math.max(0, Math.floor(count));
  if (safe >= 1_000_000) return `${(safe / 1_000_000).toFixed(1)}m`;
  if (safe >= 1_000) return `${(safe / 1_000).toFixed(1)}k`;
  return String(safe);
}

export function formatDuration(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const seconds = safe % 60;
  if (hours > 0) return `${hours}h ${minutes}m`;
  if (minutes > 0) return `${minutes}m ${seconds}s`;
  return `${seconds}s`;
}

export const goalSeconds = (goal: GoalView, nowSec: number): number =>
  goal.seconds + (goal.countedAt ? Math.max(0, nowSec - goal.countedAt) : 0);
