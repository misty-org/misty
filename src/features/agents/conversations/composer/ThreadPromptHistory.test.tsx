// T3 composer prompt history behavior, adapted to Misty thread identity and pagination.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { OpenedMessage } from "@/features/agents/channel-threads/thread_types";
import {
  buildComposerPromptHistoryEntries,
  stepComposerPromptHistory,
  type PromptHistory,
} from "./thread_prompt_history";
import { useThreadPromptHistory } from "./use_thread_prompt_history";

function message(
  id: string,
  text: string,
  options: Partial<OpenedMessage["row"]> = {},
): OpenedMessage {
  return {
    row: {
      kind: "person",
      thread_id: "t",
      sender_user_id: "me",
      body: { v: 1, text },
      id,
      ...options,
    } as OpenedMessage["row"],
    nonce: id,
    text,
  };
}
const entries = buildComposerPromptHistoryEntries(
  [message("1", "First"), message("2", "Second")],
  "t",
  "me",
);
afterEach(cleanup);

it("recalls only my own sent prompts and excludes tasks, replies from others, reports, agents and other threads", () => {
  const messages = [
    message("1", "My words"),
    message("agent", "From agent", { kind: "agent" }),
    message("other", "Other person", { sender_user_id: "other" }),
    message("outside", "Another Space", { thread_id: "other" }),
    message("task", "Automated", { body: { coreTask: { taskId: "id" } } }),
    message("report", "Report", { kind: "report" }),
    { ...message("failed", "Rejected"), failed: true },
    message("duplicate", "My words"),
    message("reply", "> Quoted text\n\n    code\n  test  "),
  ];
  expect(buildComposerPromptHistoryEntries(messages, "t", "me")).toEqual([
    { id: "duplicate", prompt: "My words" },
    { id: "reply", prompt: "    code\n  test" },
  ]);
  expect(buildComposerPromptHistoryEntries(messages, "t", "")).toEqual([]);
});

it("keeps a recalled position after pagination and ignores edited recalls", () => {
  const position = { entryId: "1", recalled: "First" };
  const input = {
    direction: "backward",
    entries: [{ id: "older", prompt: "Earlier" }, ...entries],
    position,
    currentPrompt: "First",
  } as const;
  expect(stepComposerPromptHistory(input)?.prompt).toBe("Earlier");
  expect(stepComposerPromptHistory({ ...input, currentPrompt: "First edited" })).toBeNull();
  expect(
    stepComposerPromptHistory({ ...input, direction: "forward", currentPrompt: "First edited" }),
  ).toBeNull();
});

function Box({
  scope = "a",
  read = () => ({ entries }),
}: {
  scope?: string;
  read?: () => PromptHistory;
}) {
  const [value, setText] = useState("");
  const recall = useThreadPromptHistory({ scope, read, setText, reportError: vi.fn() });
  return (
    <textarea value={value} onChange={(event) => setText(event.target.value)} onKeyDown={recall} />
  );
}
function focused() {
  const input = screen.getByRole("textbox") as HTMLTextAreaElement;
  input.focus();
  return input;
}

it("moves up and down, leaves a fresh draft untouched, and does not transfer recall state between spaces", () => {
  const box = render(<Box />);
  const input = focused();
  for (const key of [
    { key: "ArrowUp", isComposing: true },
    { key: "ArrowDown" },
    { key: "ArrowUp", ctrlKey: true },
  ]) {
    expect(fireEvent.keyDown(input, key)).toBe(true);
  }
  for (const [key, text] of [
    ["ArrowUp", "Second"],
    ["ArrowUp", "First"],
    ["ArrowDown", "Second"],
    ["ArrowDown", ""],
    ["ArrowUp", "Second"],
  ]) {
    expect(fireEvent.keyDown(input, { key })).toBe(false);
    expect(input.value).toBe(text);
  }
  box.rerender(<Box scope="b" />);
  expect(fireEvent.keyDown(input, { key: "ArrowUp" })).toBe(true);
  expect(input.value).toBe("Second");
});

it("leaves the caret free to navigate a recalled multiline prompt", () => {
  render(<Box read={() => ({ entries: [...entries, { id: "3", prompt: "One\nTwo" }] })} />);
  const input = focused();
  fireEvent.keyDown(input, { key: "ArrowUp" });
  input.setSelectionRange(5, 5);
  expect(fireEvent.keyDown(input, { key: "ArrowUp" })).toBe(true);
  input.setSelectionRange(0, 0);
  expect(fireEvent.keyDown(input, { key: "ArrowDown" })).toBe(true);
  expect(fireEvent.keyDown(input, { key: "ArrowUp" })).toBe(false);
  expect(input.value).toBe("Second");
});

it.each(["same", "edit", "down", "switch", "blur"])(
  "loads at most one earlier page per press and handles %s safely",
  async (kind) => {
    let finish!: () => void;
    const loadEarlier = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    const history: PromptHistory = { entries: [], loadEarlier };
    const box = render(<Box read={() => history} />);
    const input = focused();
    fireEvent.keyDown(input, { key: "ArrowUp" });
    fireEvent.keyDown(input, { key: "ArrowUp", repeat: true });
    expect(loadEarlier).toHaveBeenCalledOnce();
    if (kind === "edit") fireEvent.change(input, { target: { value: "new" } });
    if (kind === "down") fireEvent.keyDown(input, { key: "ArrowDown" });
    if (kind === "switch") box.rerender(<Box scope="other" read={() => history} />);
    if (kind === "blur") input.blur();
    history.entries = entries;
    await act(async () => finish());
    expect(input.value).toBe(kind === "same" ? "Second" : kind === "edit" ? "new" : "");
  },
);
