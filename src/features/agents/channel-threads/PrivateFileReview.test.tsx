import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { TurnAnswersContext } from "@/features/agents/turns/turn_answers";
import { seedItems } from "@/features/agents/turns/turn_items";
import { blankTurnMessage } from "./turn_reducer";
import type { FileReview, FileReviewState } from "./private_file_run";
import { PrivateFileReview } from "./PrivateFileReview";

const host = vi.hoisted(() => ({
  provider: vi.fn(),
  run: vi.fn(),
  stop: vi.fn(),
  invoke: vi.fn(),
  picker: vi.fn(),
  verify: vi.fn(),
  channelAnswer: vi.fn(),
}));
vi.mock("./private_file_run", () => ({
  runPrivateFiles: host.run,
  providerForFileReview: host.provider,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: host.picker }));
vi.mock("@/features/agents/agents_runtime", () => ({ readAgentsImage: vi.fn() }));
vi.mock("@/features/agents/turns/always_grants", () => ({ reloadAlwaysGrants: vi.fn() }));
vi.mock("@/features/agents/context-panel/side_panel_store", () => ({ useSidePanel: vi.fn() }));
vi.mock("@/features/agents/progress/AgentProgress", () => ({
  AgentProgress: () => null,
  runningOutput: () => "",
}));
vi.mock("@/features/agents/conversations/view/status/LiveStatus", () => ({
  LiveStatus: () => null,
}));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({
  MistyMarkdown: ({ children }: { children: string }) => <>{children}</>,
}));

beforeEach(() => {
  vi.resetAllMocks();
  host.run.mockReturnValue(host.stop);
  host.stop.mockResolvedValue(undefined);
});
afterEach(cleanup);
const review: FileReview = {
  input: {
    accountId: "me",
    place: { agentId: "a", spaceId: "s", channelId: "c", threadId: "t", projectId: "p" },
    draft: "",
    files: [
      {
        name: "Notes.txt",
        id: "attachment_x",
        mimeType: "text/plain",
        state: "ready",
        previewUrl: "blob:doc",
        byteSize: 5,
        width: 1,
        height: 1,
      },
    ],
    planning: false,
    reply: undefined,
  },
  prompt: "Review the attached files.",
  verify: host.verify,
};
const running: FileReviewState = {
  phase: "running",
  runId: "invocation_1",
  message: blankTurnMessage("r", ""),
  items: seedItems([
    {
      id: "permission",
      threadId: "private",
      turnId: "invocation_1",
      ordinal: 1,
      status: "waiting",
      type: "approval_request",
      requestId: "read",
      kind: "file-read",
      prompt: "Open Notes.txt?",
      options: [],
    },
  ]),
};
async function open(provider: "claude" | "codex" = "codex") {
  host.provider.mockResolvedValue(provider);
  const onClose = vi.fn(),
    onClear = vi.fn();
  const view = render(
    <TurnAnswersContext.Provider
      value={{ mayAnswer: () => true, answer: host.channelAnswer, notesInComposer: true }}
    >
      <PrivateFileReview review={review} agentName="Ada" onClose={onClose} onClear={onClear} />
    </TurnAnswersContext.Provider>,
  );
  await screen.findByText(provider === "codex" ? /Codex receives/ : /Claude Code receives/);
  expect(screen.getByText("Review the attached files.")).toBeTruthy();
  expect(screen.getByText("Notes.txt")).toBeTruthy();
  expect(host.run).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Run on this Mac" }));
  expect(host.run).toHaveBeenCalledWith(review, provider, expect.any(Function));
  const update = (next: FileReviewState) => act(() => host.run.mock.calls[0][2](next));
  update(running);
  return { onClose, onClear, update, unmount: view.unmount };
}
it("routes explicit approvals only to the verified local run and keeps the shared channel untouched", async () => {
  const { update, onClear } = await open();
  expect(host.invoke).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
  await waitFor(() =>
    expect(host.invoke).toHaveBeenCalledWith("engine_answer_approval", {
      runId: "invocation_1",
      requestId: "read",
      decision: { decision: "allow_once" },
    }),
  );
  expect(host.channelAnswer).not.toHaveBeenCalled();
  update({
    ...running,
    phase: "completed",
    message: { ...running.message, content: "Local answer" },
  });
  expect(screen.getByText("Local answer")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
  expect(onClear).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Clear draft" }));
  expect(onClear).toHaveBeenCalledOnce();
});
it("rechecks scope before approval and draft clearing, then stops on navigation", async () => {
  const { unmount, update, onClear } = await open();
  host.verify.mockImplementation(() => {
    throw new Error("The account changed.");
  });
  fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
  await screen.findByText("The account changed.");
  expect(host.invoke).not.toHaveBeenCalled();
  update({ ...running, phase: "completed" });
  fireEvent.click(screen.getByRole("button", { name: "Clear draft" }));
  expect(onClear).not.toHaveBeenCalled();
  unmount();
  expect(host.stop).toHaveBeenCalledOnce();
});
it("stops the active run when the original chat unmounts", async () => {
  const { unmount, onClear } = await open();
  unmount();
  expect(host.stop).toHaveBeenCalledOnce();
  expect(onClear).not.toHaveBeenCalled();
});

it("lets the local CLI finish a plan without promoting the shared chat's permission mode", async () => {
  const { update } = await open();
  update({
    ...running,
    items: seedItems([
      {
        id: "plan",
        threadId: "private",
        turnId: "invocation_1",
        ordinal: 2,
        status: "waiting",
        type: "proposed_plan",
        planId: "p",
        streaming: false,
        markdown: "Draft plan",
        review: { state: "waiting", requestId: "r" },
      },
    ]),
  });
  expect(screen.getByText("Draft plan")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Defer plan" }));
  await waitFor(() =>
    expect(host.invoke).toHaveBeenCalledWith("engine_plan_respond", {
      planId: "p",
      decision: "defer",
      revision: null,
      feedback: undefined,
    }),
  );
  expect(host.channelAnswer).not.toHaveBeenCalled();
});

it("stops immediately on a session change even if the chat remains mounted", async () => {
  const { onClose } = await open();
  act(() => {
    window.dispatchEvent(new Event(apiSessionInvalidEvent));
  });
  expect(host.stop).toHaveBeenCalledOnce();
  expect(onClose).toHaveBeenCalledOnce();
});

it("adds a picked document only to the reviewed local CLI answer", async () => {
  const { update } = await open();
  const path = "/private/account/customer.txt";
  host.picker.mockResolvedValueOnce([path]).mockResolvedValueOnce([65, 66]);
  update({
    ...running,
    items: seedItems([
      {
        id: "question",
        threadId: "private",
        turnId: "invocation_1",
        ordinal: 3,
        type: "input_request",
        status: "waiting",
        requestId: "details",
        questions: [
          { id: "name", question: "Customer?", options: [], freeText: true, multiple: false },
        ],
      },
    ]),
  });
  fireEvent.click(screen.getByRole("button", { name: "Attach document to Customer?" }));
  await screen.findByText("customer.txt");
  expect(screen.getByText("AB")).toBeTruthy();
  expect(host.picker.mock.calls).toEqual([
    ["files_pick", expect.objectContaining({ folders: false, multiple: false })],
    ["files_pick_read", { path }],
  ]);
  expect(host.invoke).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Answer" }));
  await screen.findByText("Answered");
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
    runId: "invocation_1",
    requestId: "details",
    answers: { "Customer?": 'Attached file "customer.txt"\n"AB"' },
  });
  expect(host.channelAnswer).not.toHaveBeenCalled();
});

it("reviews guided Claude choices privately and sends only the typed answer and chosen label", async () => {
  const { update } = await open("claude");
  update({
    ...running,
    items: seedItems([
      {
        id: "question",
        threadId: "private",
        turnId: "invocation_1",
        ordinal: 3,
        type: "input_request",
        status: "waiting",
        requestId: "scope",
        questions: [
          { id: "name", question: "Subject?", options: [], freeText: true, multiple: false },
          {
            id: "group",
            question: "Group?",
            options: [{ label: "Local", preview: "**Draft only**" }],
            freeText: true,
            multiple: false,
          },
        ],
      },
    ]),
  });
  const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
  click("One question at a time");
  fireEvent.change(screen.getByLabelText("Your own answer: Subject?"), {
    target: { value: "Design" },
  });
  click("Next");
  await screen.findByText("Draft only", { selector: "strong" }, { timeout: 5000 });
  fireEvent.click(screen.getByRole("radio", { name: "Local" }));
  click("Review answers");
  expect(host.invoke).not.toHaveBeenCalled();
  click("Answer");
  await screen.findByText("Answered");
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
    runId: "invocation_1",
    requestId: "scope",
    answers: { "Subject?": "Design", "Group?": "Local" },
  });
  expect(host.channelAnswer).not.toHaveBeenCalled();
});
