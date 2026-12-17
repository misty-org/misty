import {
  act,
  cleanup,
  fireEvent,
  renderHook,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { host, place, scope } from "./private_run.test_fixtures";
import { usePrivateComposer } from "@/features/agents/conversations/view/PrivateComposer";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";

vi.mock("./PrivateFileReview", () => ({
  PrivateFileReview: () => null,
  usePrivateOutput: () => ({}),
}));
vi.mock("./PortableHandoff", () => ({ PortableHandoff: () => null }));
vi.mock("./ModelComparison", () => ({ ModelComparison: () => null }));
vi.mock("./comparison_session", () => ({ useKeptComparison: () => undefined }));
vi.mock("@/features/agents/conversations/composer/controls/ComposerControls", () => ({
  useEngineModels: () => [{ id: "one", label: "One", default: true }],
}));
const prompt = "Review the branch";
const base = "a".repeat(40);
const topic = "b".repeat(40);
type Inputs = Parameters<typeof usePrivateComposer>[0];
function props(): Inputs {
  return {
    accountId: "me",
    conversationId: "t",
    draftScope: scope,
    draft: prompt,
    reply: undefined,
    privateChannel: true,
    privateFilePlace: place,
    engine: "codex",
    planning: true,
    mode: true,
    browserAttached: false,
    otherDevice: false,
    disabled: false,
    shown: true,
    sendable: true,
    agentName: "Ada",
    reportError: vi.fn(),
    onClear: vi.fn(),
    attachments: { attachments: [] } as unknown as Inputs["attachments"],
  };
}
beforeEach(() => {
  host.generation++;
  useMistyDraftAttachments.setState({ accountId: "me", generation: 4, drafts: {}, replies: {} });
  host.active.threadDrafts = { [scope]: prompt };
  host.branches.mockResolvedValue({
    head: base,
    current: "main",
    branches: [{ name: "topic", remote: false, oid: topic }],
  });
  host.models.mockResolvedValue([{ id: "one" }]);
  host.revision.mockResolvedValue([{ sha: base }]);
  host.worktree.mockImplementation(({ thread, base }) => ({ base, folder: "/chats/" + thread }));
});
afterEach(cleanup);

it("keeps the channel draft separate through branch review, consent, launch and scoped cancellation", async () => {
  const input = props();
  const submit = vi.fn();
  const hook = renderHook(() => usePrivateComposer(input));
  act(() => hook.result.current.openWorkspace?.("branch"));
  expect(input.reportError).not.toHaveBeenCalled();
  expect(hook.result.current.active).toBe(true);
  hook.result.current.sendIfReady(submit);
  expect(submit).not.toHaveBeenCalled();
  const view = render(hook.result.current.dialog);
  fireEvent.click(await screen.findByText("topic (local)"));
  expect(host.worktree).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.click(screen.getByText("Run privately"));
  await waitFor(() => expect(host.follow).toHaveBeenCalledOnce());
  expect(host.launch.mock.calls[0][0].body).toMatchObject({
    private_worktree: topic,
    engine: { model: "one", fresh: true },
    permission_mode: "plan",
    prompt,
  });
  expect(input.onClear).not.toHaveBeenCalled();
  expect(host.active.threadDrafts[scope]).toBe(prompt);
  window.dispatchEvent(new Event("mock-session-invalid"));
  await waitFor(() => expect(host.cancel).toHaveBeenCalledOnce());
  view.unmount();
  expect(submit).not.toHaveBeenCalled();
});
it.each([
  { privateChannel: false },
  { privateFilePlace: undefined },
  { otherDevice: true },
  { browserAttached: true },
  { sendable: false },
  { draft: "" },
  { mode: false },
  { shown: false },
])("declines an unavailable destination %o", (change) => {
  const { result } = renderHook(() => usePrivateComposer({ ...props(), ...change }));
  expect(result.current.openWorkspace).toBeUndefined();
  expect(host.worktree).not.toHaveBeenCalled();
});
