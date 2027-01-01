import { visibleConversationContent } from "@misty/live/conversation/conversationTurns";
import { countEditLines } from "../progress/editLineStats";
import type { Item, RequestKind } from "./turnItemTypes";
import {
  changedFiles,
  itemsToProgress,
  reasoningOf,
  stepCount,
  todosOf,
  turnSegments,
  waitingApprovals,
  type CardItem,
  type TurnHelper,
} from "./turnItems";

export type { CardItem } from "./turnItems";

/** A turn's items as the parts every app draws. */
export function turnBody(items: readonly Item[]) {
  return {
    segments: turnSegments(items).flatMap((segment) => {
      if (segment.kind !== "text" && segment.kind !== "said") return [segment];
      const text =
        segment.kind === "text"
          ? visibleConversationContent(segment.text ?? "", "assistant")
          : segment.text;
      return text ? [{ ...segment, text }] : [];
    }),
    progress: itemsToProgress(items),
    thinking: reasoningOf(items),
    todos: todosOf(items),
    approvals: waitingApprovals(items),
    changes: changedFiles(items, countEditLines),
    items,
  };
}

export type TurnBody = ReturnType<typeof turnBody>;

/** What a card says when it is only a line of text. */
export function cardLine(item: CardItem): string {
  switch (item.type) {
    case "compaction":
      if (item.status === "failed") return "Couldn’t compact the context";
      if (item.status === "running" || item.status === "pending") return "Compacting context…";
      if (item.status !== "completed") return "Stopped compacting the context";
      return item.beforeTokens && item.afterTokens
        ? `Compacted context (${item.beforeTokens.toLocaleString()} → ${item.afterTokens.toLocaleString()} tokens)`
        : "Compacted context";
    case "checkpoint":
      return `Checkpoint ${item.checkpointId} (${item.files.length} files)`;
    case "handoff":
      return `Switched engine from ${item.fromEngine} to ${item.toEngine}: ${item.summary}`;
    case "citation":
      return `“${item.quote}”${item.location ? ` — ${item.location}` : ""}`;
    case "notice":
      return item.message;
    case "secret_card":
      return `${item.label}: ${item.redacted ? "••••••••" : item.reference} (${item.provider})`;
    case "html_render":
      return item.title ?? "";
  }
}

export const requestWords: Record<RequestKind, string> = {
  command: "Run a command",
  "file-read": "Read files",
  "file-change": "Change files",
  "mcp-elicitation": "Answer a connector",
  permission: "Change its permissions",
};

export const helperWords: Record<TurnHelper["state"], string> = {
  working: "Working",
  waiting: "Waiting",
  done: "Done",
  failed: "Didn’t finish",
  stopped: "Stopped",
};

export const helperName = (helper: TurnHelper) =>
  helper.title || (helper.kind === "task" ? "Background task" : "Helper");

export const helperSteps = (helper: TurnHelper) => {
  const count = stepCount(helper);
  return count ? (count === 1 ? "1 step" : `${count} steps`) : undefined;
};

/** How a turn that didn't end by itself is told. */
export const endedWords = {
  failed: "This task didn’t finish",
  stopped: "You stopped this task",
  kept: "Changes already made were not undone.",
};
