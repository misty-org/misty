import type { TurnHelper } from "@misty/work/turns/turn_items";
import type { Item } from "@misty/work/turns/turn_item_types";
import type { BackgroundCommandItem } from "@/native/background_work";

export const stepStates = { running: "running", completed: "done", failed: "failed" } as const;

export const rowStates = {
  working: "working",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
} as const;

export interface Task {
  helper: TurnHelper;
  parentId: string;
  messageId?: string;
  subagentItem?: Item;
  childItems: Item[];
  stoppable?: boolean;
  childSessionId?: string;
}

const timeFormat = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
});

const dateTimeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function formatScheduledTime(ms: number | undefined): string | null {
  if (!ms || !Number.isFinite(ms)) return null;
  const date = new Date(ms);
  const sameDay = date.toDateString() === new Date().toDateString();
  return (sameDay ? timeFormat : dateTimeFormat).format(date);
}

export function wakeLabel(kind: string): string {
  switch (kind) {
    case "agent_finished":
      return "Waiting for agent to finish";
    case "agent_stuck":
      return "Waiting on stuck agent";
    case "bot_answered":
      return "Waiting for Bot reply";
    case "question_answered":
      return "Waiting for answer";
    case "script_changed":
      return "Waiting on script check";
    case "timer":
      return "Waiting for a time";
    case "command_ended":
      return "Waiting for a command";
    case "chat_finished":
      return "Waiting for another chat";
    case "loop":
      return "Loop";
    case "owner_message":
      return "Your message";
    default:
      return "Scheduled wake";
  }
}

export function commandStatusBadge(status: BackgroundCommandItem["status"]): {
  label: string;
  tone?: "blue" | "green" | "red";
} {
  switch (status) {
    case "running":
      return { label: "Running", tone: "blue" };
    case "completed":
      return { label: "Completed", tone: "green" };
    case "failed":
      return { label: "Failed", tone: "red" };
    case "stopped":
      return { label: "Stopped" };
  }
}

export function backgroundWorkErrorText(cause: unknown, fallback: string): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message.trim();
  if (typeof cause === "string" && cause.trim()) return cause.trim();
  return fallback;
}
