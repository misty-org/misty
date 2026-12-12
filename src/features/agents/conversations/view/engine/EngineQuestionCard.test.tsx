import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));

import { EngineQuestionCard } from "./EngineQuestionCard";
import type { ItemOf, Question } from "@/features/agents/turns/turn_item_types";

const ask = (
  extra: { questions?: Question[]; settled?: boolean } = {},
): ItemOf<"input_request"> => ({
  id: "item:t:input_request:req1",
  threadId: "t",
  turnId: "t",
  ordinal: 0,
  status: extra.settled ? "cancelled" : "waiting",
  type: "input_request",
  requestId: "req1",
  questions: extra.questions ?? [
    {
      id: "q1",
      question: "Which tests?",
      header: "Scope",
      multiple: true,
      freeText: true,
      options: [{ label: "Unit" }, { label: "End to end" }],
    },
    {
      id: "q2",
      question: "Branch name?",
      header: "",
      multiple: false,
      freeText: true,
      options: [],
    },
  ],
});

beforeEach(() => invoke.mockReset());
afterEach(cleanup);

describe("a question from an outside engine", () => {
  it("answers only once every question has an answer, sending picks and own words", async () => {
    invoke.mockResolvedValue(undefined);
    render(<EngineQuestionCard runId="run1" item={ask()} />);
    const send = screen.getByRole("button", { name: "Answer" }) as HTMLButtonElement;
    fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
    expect(send.disabled).toBe(true);
    fireEvent.change(screen.getByRole("textbox", { name: "Your own answer: Which tests?" }), {
      target: { value: "Snapshot" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Your own answer: Branch name?" }), {
      target: { value: "fix/login" },
    });
    expect(send.disabled).toBe(false);
    fireEvent.click(send);
    await waitFor(() => expect(screen.getByText("Answered")).toBeTruthy());
    expect(invoke).toHaveBeenCalledWith("engine_answer_question", {
      runId: "run1",
      requestId: "req1",
      answers: { "Which tests?": ["Unit", "Snapshot"], "Branch name?": "fix/login" },
    });
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
  });

  it("skips the question, telling the engine nothing was chosen", async () => {
    invoke.mockResolvedValue(undefined);
    render(<EngineQuestionCard runId="run1" item={ask()} />);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    await waitFor(() => expect(screen.getByText("Skipped")).toBeTruthy());
    expect(invoke.mock.calls[0]![1]).toMatchObject({ answers: null });
  });

  it("picks one option by its number when there is one question", () => {
    render(
      <EngineQuestionCard
        runId="run1"
        item={ask({
          questions: [
            {
              id: "q",
              question: "Deploy now?",
              header: "",
              multiple: false,
              freeText: false,
              options: [{ label: "Yes" }, { label: "Later" }],
            },
          ],
        })}
      />,
    );
    fireEvent.keyDown(screen.getByText("Deploy now?"), { key: "2" });
    expect(screen.getByRole("radio", { name: /Later/ }).getAttribute("aria-checked")).toBe("true");
    expect((screen.getByRole("button", { name: "Answer" }) as HTMLButtonElement).disabled).toBe(
      false,
    );
  });

  it("shows the failure and lets the person try again", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "engine_answer_question") throw new Error("The turn ended");
    });
    render(<EngineQuestionCard runId="run1" item={ask()} />);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(await screen.findByText("The turn ended")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Skip" })).toBeTruthy();
  });

  it("stops waiting once the engine has moved on", () => {
    render(<EngineQuestionCard runId="run1" item={ask({ settled: true })} />);
    expect(screen.getByText("No longer waiting")).toBeTruthy();
    expect(
      (screen.getByRole("textbox", { name: "Your own answer: Branch name?" }) as HTMLInputElement)
        .disabled,
    ).toBe(true);
  });
});
