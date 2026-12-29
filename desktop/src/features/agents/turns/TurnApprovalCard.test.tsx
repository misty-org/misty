import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));

import { TurnApprovalCard } from "./TurnApprovalCard";
import { TurnAnswersContext, type TurnAnswers } from "./turn_answers";
import type { ItemOf } from "@misty/work/turns/turn_item_types";

const item: ItemOf<"approval_request"> = {
  id: "item:run1:approval_request:abc",
  threadId: "thread",
  turnId: "run1",
  ordinal: 3,
  status: "waiting",
  type: "approval_request",
  requestId: "request:run1:abc",
  kind: "command",
  prompt: "Bash: python3 -c 'print(6*7)'",
  options: [],
};

beforeEach(() => invoke.mockReset());
afterEach(cleanup);

describe("an approval card in the turn", () => {
  it("offers Deny on the left, then Allow for this thread, Always and Allow once on the right", async () => {
    invoke.mockResolvedValue(undefined);
    render(<TurnApprovalCard runId="run1" item={item} />);
    const names = screen
      .getAllByRole("button")
      .map((button) => button.textContent)
      .filter(Boolean);
    expect(names).toEqual(["Deny", "Allow for this thread", "Always", "Allow once"]);
    fireEvent.click(screen.getByRole("button", { name: "Allow for this thread" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
        runId: "run1",
        requestId: "request:run1:abc",
        decision: { decision: "allow_thread" },
      }),
    );
  });

  it("denies with a note written on the card where the composer doesn't take it", async () => {
    invoke.mockResolvedValue(undefined);
    render(<TurnApprovalCard runId="run1" item={item} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Why not" }), {
      target: { value: "Not this folder" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
        runId: "run1",
        requestId: "request:run1:abc",
        decision: { decision: "deny_with_note", note: "Not this folder" },
      }),
    );
  });

  it("answers through the thread, with no note field, and shows no buttons to someone who may not answer", () => {
    const answer = vi.fn(async () => undefined);
    const answers = (may: boolean): TurnAnswers => ({
      mayAnswer: () => may,
      answer,
      notesInComposer: true,
    });
    const { rerender } = render(
      <TurnAnswersContext.Provider value={answers(true)}>
        <TurnApprovalCard runId="run1" item={item} />
      </TurnAnswersContext.Provider>,
    );
    expect(screen.queryByRole("textbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Always" }));
    expect(answer).toHaveBeenCalledWith("run1", "request:run1:abc", { decision: "allow_always" });
    rerender(
      <TurnAnswersContext.Provider value={answers(false)}>
        <TurnApprovalCard runId="run1" item={item} />
      </TurnAnswersContext.Provider>,
    );
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
    expect(screen.getByText("Bash")).toBeTruthy();
    expect(screen.getByText(/python3/)).toBeTruthy();
    expect(invoke).not.toHaveBeenCalled();
  });
});

const acp: ItemOf<"approval_request"> = {
  ...item,
  options: [
    { id: "native", kind: "allow_once", label: "Run command" },
    {
      id: "allow-always",
      kind: "allow_always",
      label: "Remember",
      warning: "Untrusted files could repeat this action.",
    },
    { id: "deny", kind: "reject_once", label: "Reject" },
  ],
};

it("shows the provider warning before a remembered choice and answers with Misty's thread scope", async () => {
  invoke.mockResolvedValue(undefined);
  render(<TurnApprovalCard runId="run1" item={acp} />);
  expect(screen.getByText("Untrusted files could repeat this action.")).toBeTruthy();
  expect(
    screen.getByRole("button", { name: "Allow once" }).getAttribute("aria-description"),
  ).toContain("Run command");
  fireEvent.keyDown(screen.getByRole("button", { name: "More approval options" }), {
    key: "Enter",
  });
  const choice = await screen.findByRole("menuitem", { name: "Allow for this thread" });
  expect(choice.getAttribute("aria-description")).toContain("Untrusted files");
  fireEvent.click(choice);
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
      runId: "run1",
      requestId: acp.requestId,
      decision: { decision: "allow_thread" },
    }),
  );
});
it("cannot submit an old note or reuse an answer after a different request arrives", () => {
  const view = render(<TurnApprovalCard runId="run1" item={acp} />);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "private note" } });
  view.rerender(<TurnApprovalCard runId="run1" item={{ ...acp, requestId: "second" }} />);
  expect((screen.getByRole("textbox") as HTMLInputElement).value).toBe("");
  expect(invoke).not.toHaveBeenCalled();
});
it("allows cancellation without selecting a provider-defined persistent denial", async () => {
  invoke.mockResolvedValue(undefined);
  render(
    <TurnApprovalCard
      runId="run1"
      item={{ ...acp, options: [{ id: "rejected", kind: "reject_always", label: "Deny once" }] }}
    />,
  );
  expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
  fireEvent.keyDown(screen.getByRole("button", { name: "More approval options" }), {
    key: "Enter",
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Cancel" }));
  expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
    runId: "run1",
    requestId: acp.requestId,
    decision: { decision: "cancel" },
  });
});
