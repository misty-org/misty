// T3 Code historicalMessage and ContextHandoffDelivery (3230a8a3, MIT
// © 2026 T3 Tools Inc.). Project the active branch into attributed text
// without sending service IDs, native sessions or raw tool state.
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import type { OpenedMessage } from "./thread_types";
import { threadPositions } from "./thread_moves";
import {
  DEFAULT_HANDOFF_TOKEN_CAP,
  handoffBudget,
  historyCost,
  quoteSlashCommands,
  renderHistory,
  selectHistory,
  withInlineContext,
  type HistoricalMessage,
} from "./handoff_budget";

export function handoffHistory(opened: readonly OpenedMessage[], account: string, thread: string) {
  const { unsaid } = threadPositions(opened);
  const messages: HistoricalMessage[] = [];
  const seen = new Set<string>();
  let run = 0;
  for (const { row, turn, text, failed } of opened) {
    if (
      !thread ||
      !account ||
      row.thread_id !== thread ||
      row.sender_user_id !== account ||
      (row.runner_user_id && row.runner_user_id !== account)
    )
      throw new Error("This chat contains activity outside your private thread.");
    if (failed || !row.id || seen.has(row.id) || unsaid.has(row.id)) continue;
    seen.add(row.id);
    const add = (
      kind: HistoricalMessage["kind"],
      value: string | undefined,
      status = "completed",
    ) => {
      if (typeof value !== "string" || !value.trim()) return;
      messages.push({
        kind,
        role: kind === "user_message" ? "user" : "assistant",
        text: quoteSlashCommands(value),
        itemId: String(messages.length + 1),
        threadId: "source",
        runId: String(run),
        providerThreadId: null,
        status,
      });
    };
    if (row.kind === "person") {
      run++;
      add("user_message", text);
      continue;
    }
    if (row.kind !== "agent" || !turn) continue;
    let answered = false;
    for (const item of turn.items) {
      if (item.parentId) continue;
      const status = item.status === "completed" ? "completed" : "partial";
      if (item.type === "assistant_message" && item.text?.trim()) {
        answered = true;
        add("assistant_message", item.text, status);
      }
      if (item.type === "proposed_plan") add("proposed_plan", item.markdown, status);
      if (item.type === "command" && Number.isInteger(item.exitCode))
        add("command_execution", "Command exited with code " + item.exitCode + ".", status);
      if (item.type === "file_change")
        add("file_change", "Changed files in the original workspace.", status);
      if (item.type === "interrupt_result")
        add("run_interrupt_result", "The turn was interrupted.", "partial");
    }
    if (!answered && turn.message.state !== "failed") {
      add(
        "assistant_message",
        turn.message.content,
        turn.done && turn.message.state === "completed" ? "completed" : "partial",
      );
    }
  }
  return messages;
}

export type HistoryScope = "loaded" | "recent" | "conversation" | { items: readonly string[] };
export function handoffPreview(
  source: { prompt: string; messages: HistoricalMessage[]; hasOlder: boolean },
  target: { contextWindow?: number; instructions: string },
  scope: HistoryScope,
  tokenCap = DEFAULT_HANDOFF_TOKEN_CAP,
) {
  const budget = handoffBudget({
    tokenCap: Math.max(1024, Math.min(64000, tokenCap)),
    userText: source.prompt,
    agentInstructions: target.instructions,
    modelContextWindow: target.contextWindow,
  });
  const original = source.messages;
  const picked = typeof scope === "object" ? new Set(scope.items) : undefined;
  const messages = picked
    ? original.filter((item) => picked.has(item.itemId))
    : scope === "recent"
      ? original.slice(
          Math.max(
            0,
            original.findLastIndex((item) => item.kind === "user_message"),
          ),
        )
      : scope === "conversation"
        ? original.filter(
            (item) => item.kind === "assistant_message" || item.kind === "user_message",
          )
        : original;
  if (picked && !messages.length) throw Error("Select at least one conversation message.");
  const coverage = [
    "Provider handoff from one private thread.",
    source.hasOlder ? "Earlier messages remain in the original chat." : "",
    "Ask the user for any missing context.",
  ]
    .filter(Boolean)
    .join(" ");
  const selected = selectHistory({
    messages,
    coverage,
    omittedItems: original.length - messages.length,
    budget,
  });
  if (picked && picked.size !== selected.messages.length)
    throw Error(
      "Your selection exceeds this history budget. Choose fewer messages or increase the budget.",
    );
  const cost = historyCost(selected.messages, selected.context);
  if (
    !selected.messages.some(
      (message) => message.kind === "user_message" || message.kind === "assistant_message",
    ) ||
    cost > budget
  )
    throw new Error(
      "No intact conversation fits. Try a larger model window, increase the history budget or shorten your prompt.",
    );
  const prompt = withInlineContext(
    renderHistory(selected.messages, selected.context),
    source.prompt,
  );
  if (containsReviewCredential(prompt) || containsReviewCredential(target.instructions))
    throw Error("Remove credentials or exclude sensitive messages before handing off.");
  return {
    prompt,
    count: selected.messages.length,
    omitted: selected.omittedItems,
    cost,
    budget,
  };
}
