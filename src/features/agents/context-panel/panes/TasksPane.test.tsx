import { createRef } from "react";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";
import { afterEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import TasksPane from "./TasksPane";

const inspect = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/tools/delegation_runs", () => ({ delegatedWorker: inspect }));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/agents/turns/turn_items_store", () => ({ useTurnItemsStore: () => ({}) }));
vi.mock("@/features/agents/turns/turn_view", () => ({
  turnView: () => ({
    background: 0,
    helpers: [{ id: "native", kind: "agent", title: "Research", state: "working", steps: [] }],
  }),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: () => [
    {
      id: "message",
      role: "assistant",
      invocationId: "parent",
      subagents: [
        {
          invocationId: "child",
          goal: "Edit",
          state: "running",
          engine: "claude",
          model: "sonnet",
        },
        { invocationId: "ended", goal: "Verify", state: "completed", engine: "grok" },
      ],
    },
  ],
}));

afterEach(() => {
  cleanup();
  useSideThread.getState().close();
  inspect.mockReset();
});
it("labels running and finished tasks while only active delegated children can be stopped", async () => {
  inspect.mockResolvedValue({ outcome: "stopped" });
  render(<TasksPane conversationId="chat" />);
  expect(screen.getByText("Research")).toBeTruthy();
  expect(screen.getByText("Claude Code / sonnet")).toBeTruthy();
  expect(screen.getByText("Grok CLI")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  expect(inspect).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByRole("button", { name: "Stop task" }));
  await waitFor(() =>
    expect(inspect).toHaveBeenCalledExactlyOnceWith(
      "parent",
      "child",
      expect.objectContaining({ conversationId: "chat", stop: true }),
    ),
  );
});

it("reads the complete local result only when a delegated row opens", async () => {
  inspect.mockResolvedValue({ state: "completed", answer: "Complete answer" });
  render(<TasksPane conversationId="chat" />);
  expect(inspect).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Verify"));
  expect(await screen.findByText("Complete answer")).toBeTruthy();
  expect(inspect).toHaveBeenCalledExactlyOnceWith(
    "parent",
    "ended",
    expect.objectContaining({ conversationId: "chat", stop: false }),
  );
  expect(screen.getByRole("button", { name: "Copy result" })).toBeTruthy();
});

it("retries a failed result lookup without exposing the native error", async () => {
  inspect
    .mockRejectedValueOnce(new Error("sensitive host detail"))
    .mockResolvedValueOnce({ state: "completed", answer: "Recovered answer" });
  render(<TasksPane conversationId="chat" />);
  fireEvent.click(screen.getByText("Verify"));
  expect(await screen.findByText("Couldn’t load the full task result.")).toBeTruthy();
  expect(screen.queryByText(/sensitive host detail/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByText("Recovered answer")).toBeTruthy();
  expect(inspect.mock.calls.map(([parent, id]) => [parent, id])).toEqual([
    ["parent", "ended"],
    ["parent", "ended"],
  ]);
});

it("allows a retry on the same child when native cancellation is unconfirmed", async () => {
  inspect
    .mockResolvedValueOnce({ outcome: "running" })
    .mockResolvedValueOnce({ outcome: "stopped" });
  render(<TasksPane conversationId="chat" />);
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  fireEvent.click(await screen.findByRole("button", { name: "Stop task" }));
  expect(await screen.findByText(/wasn’t confirmed/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Stop task" }));
  await waitFor(() => expect(inspect).toHaveBeenCalledTimes(2));
  expect(inspect.mock.calls.map(([parent, id]) => [parent, id])).toEqual([
    ["parent", "child"],
    ["parent", "child"],
  ]);
});

const selectHelper = (helperId: string, frame?: string) =>
  act(() =>
    useSideThread.getState().show({
      kind: "helper",
      conversationId: "chat",
      runId: "parent",
      messageId: "message",
      helperId,
      frame,
    }),
  );

it("changes focused children while Tasks is open and returns focus to the right task", async () => {
  inspect
    .mockResolvedValueOnce({ state: "running", answer: "Working" })
    .mockResolvedValue({ state: "completed", answer: "Verified" });
  render(<TasksPane conversationId="chat" />);
  selectHelper("child");
  expect(await screen.findByText("Working")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Back to tasks" })).toBe(document.activeElement);
  selectHelper("ended");
  expect(await screen.findByText("Verified")).toBeTruthy();
  expect(screen.queryByText("Working")).toBeNull();
  expect(inspect.mock.calls[0][2].signal.aborted).toBe(true);
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Back to tasks" }));
  expect(screen.getByText("Verify").closest("button")).toBe(document.activeElement);
});

it("opens native details read-only and focuses the exact parent in the originating split", async () => {
  const transcript = createRef<HTMLDivElement>();
  render(
    <TaskParentContext.Provider value={{ scope: "frame", conversationId: "chat", transcript }}>
      <div data-message-id="message" data-parent-run="parent" tabIndex={-1} />
      <div ref={transcript}>
        <div data-message-id="message" data-parent-run="other" tabIndex={-1} />
        <div
          data-testid="parent"
          data-message-id="message"
          data-parent-run="parent"
          tabIndex={-1}
        />
      </div>
      <TasksPane conversationId="chat" />
    </TaskParentContext.Provider>,
  );
  const parent = screen.getByTestId("parent");
  parent.scrollIntoView = vi.fn();
  selectHelper("child", "other-frame");
  expect(screen.queryByRole("button", { name: "Back to tasks" })).toBeNull();
  fireEvent.click(screen.getByText("Research"));
  fireEvent.click(screen.getByRole("button", { name: "Focus task" }));
  expect(screen.getByRole("heading", { name: "Research" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  expect(inspect).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Jump to parent message" }));
  await waitFor(() => expect(document.activeElement).toBe(parent));
  expect(parent.scrollIntoView).toHaveBeenCalledOnce();
  expect(useSideThread.getState().open).toBeNull();
});

it("keeps the child open when its parent is no longer in the transcript", () => {
  const transcript = createRef<HTMLDivElement>();
  render(
    <TaskParentContext.Provider value={{ scope: "frame", conversationId: "chat", transcript }}>
      <div ref={transcript}>
        <div data-message-id="message" data-parent-run="unrelated" tabIndex={-1} />
      </div>
      <TasksPane conversationId="chat" />
    </TaskParentContext.Provider>,
  );
  selectHelper("native", "frame");
  fireEvent.click(screen.getByRole("button", { name: "Jump to parent message" }));
  expect(screen.getByText(/parent message is no longer visible/)).toBeTruthy();
  expect(screen.getByRole("heading", { name: "Research" })).toBeTruthy();
  expect(inspect).not.toHaveBeenCalled();
});
