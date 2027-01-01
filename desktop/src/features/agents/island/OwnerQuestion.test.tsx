import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";

const mocks = vi.hoisted(() => ({ answer: vi.fn() }));
vi.mock("@features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@features/account/remoteDevices", () => ({ answerQuestion: mocks.answer }));

const { OwnerQuestion, useOpenQuestions } = await import("./OwnerQuestion");

const question = (more: Partial<BotApprovalQuestion> = {}) =>
  ({
    id: "q1",
    bot_id: "",
    kind: "approval",
    action: "tasks.delete",
    summary: "Delete MIS-12",
    details: { task: "MIS-12" },
    taint_sources: [],
    from: [],
    state: "pending",
    expires_at: "2099-01-01T00:00:00Z",
    ...more,
  }) as BotApprovalQuestion;

beforeEach(() => {
  mocks.answer.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("sends the owner's answer and only then lets the question go", async () => {
  const onAnswered = vi.fn();
  const asked = question();
  render(<OwnerQuestion question={asked} name="Claude" onAnswered={onAnswered} />);
  expect(screen.getByText("MIS-12")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Don’t allow" }));
  await waitFor(() => expect(onAnswered).toHaveBeenCalledWith("q1"));
  expect(mocks.answer).toHaveBeenCalledWith("me", asked, "refused");
});

it("keeps the question and says why when the answer didn't go out", async () => {
  mocks.answer.mockRejectedValue(new Error("Touch ID was canceled."));
  const onAnswered = vi.fn();
  render(<OwnerQuestion question={question()} name="Claude" onAnswered={onAnswered} />);
  fireEvent.click(screen.getAllByRole("button")[0]!);
  expect(await screen.findByText("Touch ID was canceled.")).toBeTruthy();
  expect(onAnswered).not.toHaveBeenCalled();
});

it("sends nothing when what comes before the answer fails", async () => {
  render(
    <OwnerQuestion
      question={question({ bot_id: "b1" })}
      name="Scout"
      onAnswered={vi.fn()}
      beforeAnswer={() => Promise.reject(new Error("Card not saved"))}
    />,
  );
  fireEvent.click(screen.getAllByRole("button")[0]!);
  expect(await screen.findByText("Card not saved")).toBeTruthy();
  expect(mocks.answer).not.toHaveBeenCalled();
});

it("says when something from one Space would leave it", () => {
  const from = [{ space_id: "s1", name: "Design", page: "tasks" }];
  render(<OwnerQuestion question={question({ from })} name="Claude" onAnswered={vi.fn()} />);
  expect(screen.getByText("This would take something from Design outside.")).toBeTruthy();
});

it("drops a question when its time is up", () => {
  vi.useFakeTimers();
  vi.setSystemTime("2026-12-26T10:00:00Z");
  function Open({ all }: { all: BotApprovalQuestion[] }) {
    return <p>{useOpenQuestions(all).map((item) => item.id)}</p>;
  }
  const soon = question({ expires_at: "2026-12-26T10:00:10Z" });
  const answered = question({ id: "q2", state: "allowed_once" });
  const { container } = render(<Open all={[soon, answered]} />);
  expect(container.textContent).toBe("q1");
  act(() => void vi.advanceTimersByTime(11_000));
  expect(container.textContent).toBe("");
});
