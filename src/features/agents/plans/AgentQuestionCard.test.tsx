import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AgentQuestionCard } from "./AgentQuestionCard";
import { useCollaborationStore } from "./store";
import type { AgentQuestionSet } from "./plan_types";

const questionSet: AgentQuestionSet = {
  id: "q1",
  runId: "r1",
  conversationId: "c1",
  state: "pending",
  handedOff: false,
  createdAt: "2026-11-30T00:00:00.000Z",
  expiresAt: "2026-12-01T00:00:00.000Z",
  questions: [
    {
      question: "Which database?",
      header: "Storage",
      multiSelect: false,
      options: [
        { label: "Postgres", description: "Relational" },
        { label: "SQLite", description: "One file" },
      ],
    },
    {
      question: "Which platforms?",
      header: "",
      multiSelect: true,
      options: [
        { label: "macOS", description: "" },
        { label: "Windows", description: "" },
      ],
    },
  ],
} as AgentQuestionSet;

const answer = vi.fn();
const original = useCollaborationStore.getState().answer;

beforeEach(() => {
  answer.mockReset();
  useCollaborationStore.setState({ answer });
});

afterEach(() => {
  cleanup();
  useCollaborationStore.setState({ answer: original });
});

function show(onContinue = vi.fn()) {
  render(<AgentQuestionCard questionSet={questionSet} agentName="Scout" onContinue={onContinue} />);
  return onContinue;
}

describe("a question an agent asks", () => {
  it("steps through each question and sends the answers to the agent", async () => {
    answer.mockResolvedValue("Here are my answers");
    const onContinue = show();
    expect(screen.getByText("Which database?")).toBeTruthy();
    const next = screen.getByRole("button", { name: "Next" }) as HTMLButtonElement;
    expect(next.disabled).toBe(true);

    fireEvent.click(screen.getByRole("radio", { name: /Postgres/ }));
    expect(next.disabled).toBe(false);
    fireEvent.click(next);

    expect(screen.getByText("Which platforms?")).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox", { name: /macOS/ }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Windows/ }));
    fireEvent.click(screen.getByRole("button", { name: "Answer" }));

    await waitFor(() => expect(onContinue).toHaveBeenCalledWith("Here are my answers"));
    expect(answer).toHaveBeenCalledWith(questionSet, [
      { selected: ["Postgres"], other: "" },
      { selected: ["macOS", "Windows"], other: "" },
    ]);
  });

  it("takes an answer of the person's own, and goes back to change an earlier one", () => {
    show();
    fireEvent.change(screen.getByRole("textbox", { name: "Other answer" }), {
      target: { value: "DuckDB" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect((screen.getByRole("textbox", { name: "Other answer" }) as HTMLInputElement).value).toBe(
      "DuckDB",
    );
  });

  it("picks an option by its number key and moves on with Enter", () => {
    show();
    const card = screen.getByText("Which database?");
    fireEvent.keyDown(card, { key: "2" });
    expect(screen.getByRole("radio", { name: /SQLite/ }).getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(card, { key: "Enter" });
    expect(screen.getByText("Which platforms?")).toBeTruthy();
  });

  it("folds away to one line saying what waits, and opens again", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Hide questions" }));
    expect(screen.getByText(/2 questions from Scout waiting/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Answer" }));
    expect(screen.getByText("Which database?")).toBeTruthy();
  });

  it("says why the answers couldn't be saved and stays open", async () => {
    answer.mockRejectedValue(new Error("The run has ended"));
    const onContinue = show();
    fireEvent.click(screen.getByRole("radio", { name: /Postgres/ }));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("checkbox", { name: /macOS/ }));
    fireEvent.click(screen.getByRole("button", { name: "Answer" }));
    expect(await screen.findByText("The run has ended")).toBeTruthy();
    expect(onContinue).not.toHaveBeenCalled();
  });
});
