import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { PortableHandoff } from "./PortableHandoff";
import type { HistoricalMessage } from "./handoff_budget";
import type { HandoffDraft } from "./portable_handoff";

const host = vi.hoisted(() => ({
  read: vi.fn(),
  save: vi.fn(),
  start: vi.fn(),
  list: vi.fn(),
  stop: vi.fn(),
  close: vi.fn(),
}));
vi.mock("./handoff_page", () => ({ readEarlierHandoff: host.read, saveHandoffDraft: host.save }));
vi.mock("./portable_handoff", () => ({ handoffTargets: host.list, startHandoff: host.start }));
vi.mock("./PrivateFileReview", () => ({ usePrivateOutput: () => ({ answer: "", content: null }) }));
vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
const review = {
  input: { planning: true },
  prompt: "Continue",
  hasOlder: true,
  messages: [
    {
      runId: "1",
      threadId: "source",
      providerThreadId: null,
      role: "user",
      kind: "user_message",
      itemId: "a",
      text: "Original task",
      status: "completed",
    },
    {
      runId: "1",
      threadId: "source",
      providerThreadId: null,
      role: "user",
      kind: "user_message",
      itemId: "b",
      text: "Latest",
      status: "completed",
    },
  ] satisfies HistoricalMessage[],
} as unknown as HandoffDraft;
const model = { id: "a", name: "Local · Claude · Model", instructions: "Answer briefly." };
beforeEach(() => {
  vi.clearAllMocks();
  host.list.mockResolvedValue([model]);
  host.start.mockImplementation((_review, _target, _scope, _cap, _prompt, update) => {
    update({ phase: "preparing" });
    return host.stop;
  });
});
afterEach(cleanup);

it("reviews the full prompt before launching and cancels on a session change", async () => {
  const panel = render(<PortableHandoff visible review={review} onClose={host.close} />);
  await screen.findByText(/Original task/);
  expect(screen.getByText(/Earlier messages are unloaded/)).toBeTruthy();
  expect(screen.getByText(/Answer briefly/)).toBeTruthy();
  expect(host.start).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Start handoff" }));
  const args = host.start.mock.calls[0];
  expect(args.slice(0, 4)).toEqual([review, model, "loaded", 16000]);
  expect(args[4]).toContain("Original task");
  expect(args[4]).toMatch(/Continue$/);
  expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
  act(() => window.dispatchEvent(new Event(apiSessionInvalidEvent)));
  panel.unmount();
  expect(host.stop).toHaveBeenCalledOnce();
  expect(host.close).toHaveBeenCalledOnce();
});

it("will not launch an empty or oversized handoff", async () => {
  host.list.mockResolvedValue([{ ...model, contextWindow: 100 }]);
  render(<PortableHandoff visible review={review} onClose={host.close} />);
  expect((await screen.findByRole("alert")).textContent).toMatch(/No intact/);
  fireEvent.click(screen.getByRole("button", { name: "Start handoff" }));
  expect(host.start).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Back to draft" }));
  expect(host.close).toHaveBeenCalledOnce();
});

it("retrieves and saves only when asked, without starting a run", async () => {
  host.read.mockResolvedValue({
    ...review,
    hasOlder: false,
    messages: [{ ...review.messages[0], itemId: "prior", text: "Early task" }, ...review.messages],
  });
  render(<PortableHandoff visible review={review} onClose={host.close} />);
  await screen.findByText(/Original task/);
  expect(host.read).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Load earlier messages" }));
  await screen.findByText(/Early task/);
  expect(host.save).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Save prompt as a local draft" }));
  await screen.findByText(/Saved in Local drafts/);
  expect(host.save.mock.calls[0][2]).toContain("Early task");
  expect(host.start).not.toHaveBeenCalled();
});
