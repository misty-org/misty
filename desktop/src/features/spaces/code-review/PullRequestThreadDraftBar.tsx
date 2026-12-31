import { useState } from "react";
import { OptionSelect, Text, type PullRequestThread } from "@misty-ui/desktop";
import { ReviewDraftButtons } from "./ReviewDraftButtons";
import {
  formatPullRequestThreadDraft,
  formatPullRequestThreadsDraft,
  type ReviewDraftMode,
} from "./reviewDraftPrompts";

function threadPickerLabel(thread: PullRequestThread, index: number): string {
  const path = thread.path?.trim();
  const at =
    path && typeof thread.line === "number" && thread.line > 0
      ? `${path}:${thread.line}`
      : path || `Thread #${index + 1}`;
  const author = thread.comments[0]?.author?.trim();
  const status = thread.resolved ? " (resolved)" : "";
  return author ? `${at}, ${author}${status}` : `${at}${status}`;
}

export function PullRequestThreadDraftBar({
  number,
  headSha,
  threads,
  busy,
  onDraft,
}: {
  number: number;
  headSha: string;
  threads: readonly PullRequestThread[];
  busy: boolean;
  onDraft(mode: ReviewDraftMode, title: string, prompt: string): void;
}) {
  const [selectedThreadId, setSelectedThreadId] = useState("");
  if (!threads.length) return null;

  const unresolved = threads.filter((row) => !row.resolved);
  const allUnresolvedOption = unresolved.length > 1 ? "__all_unresolved__" : "";
  const effectiveId =
    selectedThreadId &&
    (selectedThreadId === allUnresolvedOption || threads.some((row) => row.id === selectedThreadId))
      ? selectedThreadId
      : allUnresolvedOption || threads[0]!.id;

  const trigger = (mode: ReviewDraftMode) => {
    if (effectiveId === "__all_unresolved__") {
      onDraft(
        mode,
        mode === "quote"
          ? `Quote unresolved review threads on #${number}`
          : `Send unresolved review threads on #${number} to agent`,
        formatPullRequestThreadsDraft({ number, headSha }, unresolved, mode),
      );
      return;
    }
    const picked = threads.find((row) => row.id === effectiveId) ?? threads[0]!;
    const label = picked.path
      ? `${picked.path}${picked.line ? `:${picked.line}` : ""}`
      : `#${number}`;
    onDraft(
      mode,
      mode === "quote"
        ? `Quote review thread on ${label}`
        : `Send review thread on ${label} to agent`,
      formatPullRequestThreadDraft({ number, headSha }, picked, mode),
    );
  };

  const selectedRow = threads.find((row) => row.id === effectiveId);
  const itemLabel =
    effectiveId === "__all_unresolved__"
      ? `${unresolved.length} unresolved review threads`
      : selectedRow?.path
        ? `review thread on ${selectedRow.path}`
        : `review thread in #${number}`;

  return (
    <div className="flex min-w-0 items-center justify-between gap-2">
      {threads.length > 1 ? (
        <div className="min-w-0 flex-1">
          <OptionSelect
            aria-label="Review thread to draft"
            value={effectiveId}
            disabled={busy}
            onValueChange={setSelectedThreadId}
            options={[
              ...(allUnresolvedOption
                ? [
                    {
                      value: allUnresolvedOption,
                      label: `All unresolved threads (${unresolved.length})`,
                    },
                  ]
                : []),
              ...threads.map((row, index) => ({
                value: row.id,
                label: threadPickerLabel(row, index),
              })),
            ]}
          />
        </div>
      ) : (
        <Text size="meta" tone="muted" full className="min-w-0 flex-1">
          {threadPickerLabel(threads[0]!, 0)}
        </Text>
      )}
      <ReviewDraftButtons
        itemLabel={itemLabel}
        disabled={busy}
        onQuote={() => trigger("quote")}
        onSend={() => trigger("send")}
      />
    </div>
  );
}
