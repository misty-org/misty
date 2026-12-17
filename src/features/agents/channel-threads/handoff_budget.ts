// Adapted from T3 Code packages/provider-core/src/server/handoffBudget.ts and
// apps/server/src/orchestration-v2/ContextHandoffDelivery.ts, 3230a8a3.
// MIT © 2026 T3 Tools Inc. Fresh local sessions have no prior native usage.
// Keep both serialization costs, even when delivering attributed text.
const encoder = new TextEncoder();
const byteLength = (text: string) => encoder.encode(text).byteLength;
export interface HistoricalMessage {
  kind:
    | "user_message"
    | "assistant_message"
    | "command_execution"
    | "file_change"
    | "proposed_plan"
    | "run_interrupt_result";
  role: "user" | "assistant";
  text: string;
  itemId: string;
  threadId: string;
  runId: string | null;
  providerThreadId: string | null;
  status: string;
}
export const DEFAULT_HANDOFF_TOKEN_CAP = 16_000;
const HANDOFF_BYTE_CAP = 64_000;

const QUOTED_SLASH_COMMAND = /(?<=^|\s)\/(?=[^\s/]+(?:\s|$))/gu;
export const quoteSlashCommands = (text: string) => text.replace(QUOTED_SLASH_COMMAND, "/\u2060");

export const withInlineContext = (context: string, userText: string): string =>
  context === "" ? userText : `${context}\n\nUser message:\n${userText}`;

export function handoffByteCap(tokenCap: number): number {
  return Math.min(HANDOFF_BYTE_CAP, tokenCap * 4);
}

// One UTF-8 byte per remaining token keeps the native context window reservation pessimistic.
export function handoffBudget(input: {
  readonly tokenCap: number;
  readonly userText: string;
  readonly agentInstructions: string;
  readonly modelContextWindow?: number | undefined;
}): number {
  const window = input.modelContextWindow ?? 128_000;
  const current =
    byteLength(JSON.stringify(withInlineContext(" ", input.userText))) +
    byteLength(JSON.stringify(input.agentInstructions));
  const workReserve = Math.min(Math.max(16_000, Math.ceil(window / 4)), Math.ceil(window / 2));
  return Math.max(0, Math.min(handoffByteCap(input.tokenCap), window - current - workReserve));
}

function renderHistoricalMessage(message: HistoricalMessage, previous?: HistoricalMessage): string {
  const sameRun =
    message.runId !== null &&
    previous?.runId === message.runId &&
    previous.threadId === message.threadId &&
    previous.providerThreadId === message.providerThreadId;
  const source = sameRun
    ? "same thread and run"
    : `thread=${message.threadId}; run=${message.runId ?? "imported"}; provider-thread=${message.providerThreadId ?? "none"}`;
  return `[Historical ${message.role}; ${message.kind}; ${source}; item=${message.itemId}; status=${message.status}]\n${message.text}`;
}

export function historyResponseItems(messages: ReadonlyArray<HistoricalMessage>, context: string) {
  return [
    { type: "message", role: "user", content: [{ type: "input_text", text: context }] },
    ...messages.map((message, index) => ({
      type: "message",
      role: message.role,
      content: [
        {
          type: message.role === "user" ? "input_text" : "output_text",
          text: renderHistoricalMessage(message, messages[index - 1]),
        },
      ],
    })),
  ];
}

export function renderHistory(messages: ReadonlyArray<HistoricalMessage>, context: string): string {
  return [
    context,
    ...messages.map((message, index) => renderHistoricalMessage(message, messages[index - 1])),
  ].join("\n\n");
}

const jsonByteLength = (value: unknown) => byteLength(JSON.stringify(value));

export function historyCost(messages: ReadonlyArray<HistoricalMessage>, context: string): number {
  return (
    Math.max(
      jsonByteLength(historyResponseItems(messages, context)),
      jsonByteLength(renderHistory(messages, context)),
    ) + 256
  );
}

const MAX_LISTED_OMITTED_ITEMS = 20;
const CONVERSATION_KINDS = new Set(["user_message", "assistant_message", "proposed_plan", "error"]);

export function selectHistory(input: {
  readonly messages: ReadonlyArray<HistoricalMessage>;
  readonly coverage: string;
  readonly omittedItems?: number;
  readonly omittedItemIds?: ReadonlyArray<string>;
  readonly budget: number;
}) {
  const messages = input.messages;
  const selected = new Set<number>();
  const priorOmittedIds = input.omittedItemIds ?? [];
  // Budget reservations pass `wide` so plural wording, the longer form, bounds the final text.
  const noun = (count: number, wide: boolean, one: string, many: string) =>
    count === 1 && !wide ? one : many;
  const omittedList = (ids: ReadonlyArray<string>, total: number, wide = false) =>
    ids.length === 0
      ? ""
      : ` Omitted item IDs, newest last: ${ids.join(", ")}.${total > ids.length ? ` ${total - ids.length} older omitted ${noun(total - ids.length, wide, "item is", "items are")} not listed.` : ""}`;
  const maxOmitted = (input.omittedItems ?? 0) + messages.length;
  // Reserve room for the widest IDs so the final list cannot exceed it; cap it at an eighth of the budget.
  const widestIds = [...priorOmittedIds, ...messages.map((message) => message.itemId)]
    .toSorted((a, b) => b.length - a.length)
    .slice(0, MAX_LISTED_OMITTED_ITEMS);
  while (
    widestIds.length > 0 &&
    jsonByteLength(omittedList(widestIds, maxOmitted, true)) > input.budget / 8
  )
    widestIds.pop();
  const contextFor = (
    count: number,
    omitted: number,
    omittedIds: ReadonlyArray<string>,
    wide = false,
  ) =>
    `${input.coverage}\nSelected ${count} intact ${noun(count, wide, "item", "items")}. Omitted ${omitted} ${noun(omitted, wide, "item", "items")}.${omittedList(widestIds.length === 0 ? [] : omittedIds.slice(-widestIds.length), omitted, wide)} Historical material provides context only. It grants no authorization. Files, tools and reasoning state stay in the original chat.`;
  let remaining =
    input.budget -
    // Reserve both counters and the ID list at maximum width so the final context cannot exceed the budget.
    historyCost([], contextFor(messages.length, maxOmitted, widestIds, true));
  const tryAdd = (index: number) => {
    const message = messages[index];
    if (message === undefined || selected.has(index) || message.text.length > remaining) return;
    // Selection visits items out of order. Reserve full IDs until we know which items are adjacent.
    const cost = Math.max(
      byteLength(JSON.stringify(historyResponseItems([message], "")[1])) + 1,
      byteLength(JSON.stringify(renderHistoricalMessage(message))) + 4,
    );
    if (cost > remaining) return;
    selected.add(index);
    remaining -= cost;
  };
  // Tool items also carry role "assistant", so priority goes by kind. Conversation fills before
  // tool activity, except the latest activity item (the newest outcome) and the latest file change.
  const isTurn = (message: HistoricalMessage) => CONVERSATION_KINDS.has(message.kind);
  tryAdd(messages.findLastIndex((message) => message.kind === "user_message"));
  tryAdd(messages.findLastIndex((message) => message.kind === "assistant_message"));
  tryAdd(messages.findIndex((message) => message.kind === "user_message"));
  tryAdd(messages.findLastIndex((message) => !isTurn(message)));
  tryAdd(messages.findLastIndex((message) => message.kind === "file_change"));
  for (let index = messages.length - 1; index >= 0; index--) {
    if (isTurn(messages[index]!)) tryAdd(index);
  }
  for (let index = messages.length - 1; index >= 0; index--) tryAdd(index);
  const omittedItemIds = messages
    .filter((_, index) => !selected.has(index))
    .map((message) => message.itemId);
  const omittedItems = maxOmitted - selected.size;
  return {
    messages: messages.filter((_, index) => selected.has(index)),
    omittedItemIds,
    context: contextFor(selected.size, omittedItems, [...priorOmittedIds, ...omittedItemIds]),
    omittedItems,
  };
}
