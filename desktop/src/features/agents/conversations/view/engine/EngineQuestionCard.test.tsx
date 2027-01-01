import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@api/native/invoke", () => ({ invoke }));

import { EngineQuestionCard } from "./EngineQuestionCard";
import { HiddenQuestionBar } from "./HiddenQuestionBar";
import { forgetQuestionDrafts } from "./questionDrafts";
import { seedTurnItems, useTurnItemsStore } from "@features/agents/turns/turnItemsStore";
import { TurnAnswersContext, type TurnAnswers } from "@features/agents/turns/turnAnswers";
import type { ItemOf, Question } from "@misty/agent-kit/turns/turnItemTypes";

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

beforeEach(() => {
  invoke.mockReset();
  forgetQuestionDrafts();
  useTurnItemsStore.setState({ byRun: {} });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a question from an outside engine", () => {
  it("answers only once every question has an answer, sending picks and own words", async () => {
    invoke.mockResolvedValue(undefined);
    render(<EngineQuestionCard runId="run1" item={ask()} />);
    fireEvent.click(screen.getByRole("button", { name: "Show all questions" }));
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

  it("can't be answered by someone else, and says it still waits", () => {
    const answers = { mayAnswer: () => false, notesInComposer: false } as unknown as TurnAnswers;
    render(
      <TurnAnswersContext value={answers}>
        <EngineQuestionCard runId="run1" item={ask()} />
      </TurnAnswersContext>,
    );
    expect(screen.getByText("Waiting for an answer")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Answer" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Skip" })).toBeNull();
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

const guided = ask({
  questions: [1, 2, 3].map((position) => ({
    id: `question-${position}`,
    question: `Choose for question ${position}`,
    multiple: position === 2,
    freeText: true,
    options: [{ label: "Incremental" }, { label: "All changes" }],
  })),
});
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;
const click = (name: string) => fireEvent.click(button(name));
const advance = (ms = 200) =>
  act(() => {
    vi.advanceTimersByTime(ms);
  });

describe("guided question review", () => {
  it("advances one single choice after 200 ms, keeps keyboard focus and requires final review", async () => {
    vi.useFakeTimers();
    render(<EngineQuestionCard runId="run1" item={guided} />);
    expect(button("Next").disabled).toBe(true);
    const input = screen.getByRole("textbox");
    act(() => input.focus());
    expect(screen.getByText(/^(?:⌥|Alt\+)1$/)).toBeTruthy();
    fireEvent.keyDown(input, { key: "1", code: "Digit1", altKey: true });
    advance(199);
    expect(screen.getByText("1 of 3")).toBeTruthy();
    fireEvent.keyDown(input, { key: "2", code: "Digit2", altKey: true });
    advance(199);
    expect(screen.getByText("1 of 3")).toBeTruthy();
    advance(1);
    const first = screen.getByRole("checkbox", { name: "Incremental" });
    expect(document.activeElement).toBe(first);
    fireEvent.keyDown(first, { key: "1" });
    fireEvent.keyDown(first, { key: "2" });
    advance();
    expect(screen.getByText("2 of 3")).toBeTruthy();
    click("Next");
    fireEvent.click(screen.getByRole("radio", { name: "Incremental" }));
    advance();
    expect(screen.getByText("3 of 3")).toBeTruthy();
    expect(invoke).not.toHaveBeenCalled();
    click("Review answers");
    expect(screen.getAllByRole("textbox")).toHaveLength(3);
    expect(invoke).not.toHaveBeenCalled();
    vi.useRealTimers();
    click("Answer");
    await screen.findByText("Answered");
    expect(invoke).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
      runId: "run1",
      requestId: "req1",
      answers: {
        "Choose for question 1": "All changes",
        "Choose for question 2": ["Incremental", "All changes"],
        "Choose for question 3": "Incremental",
      },
    });
  });

  it("cancels a pending advance when editing, collapsing, navigating or switching requests", () => {
    vi.useFakeTimers();
    const view = render(<EngineQuestionCard runId="run1" item={guided} />);
    const choose = () => fireEvent.click(screen.getByRole("radio", { name: "Incremental" }));
    choose();
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Custom" } });
    advance();
    expect(screen.getByDisplayValue("Custom")).toBeTruthy();
    choose();
    click("Hide question");
    fireEvent.keyDown(screen.getByText("Choose for question 1"), { key: "2" });
    advance();
    expect(screen.queryByRole("textbox")).toBeNull();
    click("Show question");
    expect(screen.getByRole("radio", { name: "Incremental" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    click("Restore typed answer");
    expect(screen.getByDisplayValue("Custom")).toBeTruthy();
    choose();
    click("Next");
    click("Previous question");
    advance();
    expect(screen.getByText("1 of 3")).toBeTruthy();
    choose();
    click("Show all questions");
    advance();
    expect(screen.getAllByRole("textbox")).toHaveLength(3);
    click("One question at a time");
    choose();
    view.rerender(<EngineQuestionCard runId="run1" item={{ ...guided, requestId: "new" }} />);
    advance();
    expect(screen.getByText("1 of 3")).toBeTruthy();
    expect(button("Next").disabled).toBe(true);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("keeps the answers and the place when it is hidden, and when the chat is left", () => {
    seedTurnItems("run1", [guided]);
    const card = <EngineQuestionCard runId="run1" item={guided} conversationId="chat" />;
    const view = render(
      <>
        {card}
        <HiddenQuestionBar conversationId="chat" />
      </>,
    );
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Custom" } });
    click("Next");
    click("Hide question");
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByText(/question 2 of 3/)).toBeTruthy();
    click("Show");
    expect(screen.queryByText(/question 2 of 3/)).toBeNull();
    view.unmount();
    render(card);
    expect(screen.getByText("2 of 3")).toBeTruthy();
    click("Previous question");
    expect(screen.getByDisplayValue("Custom")).toBeTruthy();
  });

  it("leaves focus on another control if the person tabs away before the timer fires", () => {
    vi.useFakeTimers();
    render(<EngineQuestionCard runId="run1" item={guided} />);
    const option = screen.getByRole("radio", { name: "Incremental" });
    act(() => option.focus());
    fireEvent.click(option);
    const outside = button("Skip");
    act(() => outside.focus());
    advance();
    expect(screen.getByText("2 of 3")).toBeTruthy();
    expect(document.activeElement).toBe(outside);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("displays Markdown beside an option without activating links or sending preview data", async () => {
    const preview =
      "**Preview** [link](https://example.org) ![photo](https://example.org/photo) <img src='https://example.org'>\n\n    code";
    const question = {
      ...guided.questions[0]!,
      options: [{ label: "Original", description: "Original", preview }],
    };
    const { container } = render(
      <EngineQuestionCard runId="run1" item={ask({ questions: [question] })} />,
    );
    const text = await screen.findByText("Preview", { selector: "strong" }, { timeout: 5000 });
    expect(screen.getByText("code", { selector: "code" })).toBeTruthy();
    expect(container.querySelector("a,img,iframe,script")).toBeNull();
    fireEvent.click(text);
    expect(button("Answer").disabled).toBe(true);
    fireEvent.click(screen.getByRole("radio", { name: "Original" }));
    click("Answer");
    await screen.findByText("Answered");
    expect(invoke).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
      runId: "run1",
      requestId: "req1",
      answers: { "Choose for question 1": "Original" },
    });
  });
});
