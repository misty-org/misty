import { visibleConversationContent } from "../conversation/conversation_turns";
import { countEditLines } from "../progress/edit_line_stats";
import type { Item, ItemOf, RequestKind } from "./turn_item_types";
import {
  changedFiles,
  itemsToProgress,
  reasoningOf,
  todosOf,
  turnSegments,
  waitingApprovals,
  type TurnHelper,
} from "./turn_items";

export type CardItem = ItemOf<
  "compaction" | "checkpoint" | "notice" | "html_render" | "secret_card" | "citation" | "handoff"
>;

const cards = new Set<Item["type"]>([
  "compaction",
  "checkpoint",
  "notice",
  "html_render",
  "secret_card",
  "citation",
  "handoff",
]);

/** A turn's items as the parts every app draws. */
export function turnBody(items: readonly Item[]) {
  return {
    segments: turnSegments(items).flatMap((segment) => {
      if (segment.kind === "steps") return [segment];
      const text =
        segment.kind === "text"
          ? visibleConversationContent(segment.text ?? "", "assistant")
          : segment.text;
      return text ? [{ ...segment, text }] : [];
    }),
    cards: items.filter((item): item is CardItem => cards.has(item.type)),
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

export const helperSteps = ({ steps: { length } }: TurnHelper) =>
  length ? (length === 1 ? "1 step" : `${length} steps`) : undefined;

/** How a turn that didn't end by itself is told. */
export const endedWords = {
  failed: "This task didn’t finish",
  stopped: "You stopped this task",
  kept: "Changes already made were not undone.",
};
