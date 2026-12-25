import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { agentChanged, finishAgentReview } from "@misty/work/project/agent_review_store";
import { AgentReviewFiles } from "./AgentReviewFiles";
import type { EditorOwner } from "./workspace_drafts";

const undo = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("./agent_reviews", async (original) => ({
  ...(await original<object>()),
  refreshReviews: vi.fn(async () => {}),
  undoAgentEdits: undo,
}));
vi.mock("@/features/app-windows", () => ({ setWorkspaceFileDirty: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
  hasPendingChatEditsIn: () => false,
}));

const owner: EditorOwner = {
  account: "me",
  scope: "window",
  workspaceId: "workspace",
  viewId: "view",
  root: "/listed",
};
const paths = ["/listed/a.ts", "/listed/src/new.ts", "/other/x.ts"];
beforeEach(() => {
  agentChanged(paths[0]!, "one\n", "ONE\n");
  agentChanged(paths[1]!, null, "new\n");
  agentChanged(paths[2]!, "x", "y");
});
afterEach(() => {
  cleanup();
  paths.forEach(finishAgentReview);
  vi.clearAllMocks();
});

it("lists this workspace's files, and keeps or undoes them one by one or together", async () => {
  const open = vi.fn();
  render(<AgentReviewFiles owner={owner} active="a.ts" onOpen={open} />);
  expect(screen.getByText("2 files to review")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Show files to review" }));
  expect(screen.getByText("1 change")).toBeTruthy();
  fireEvent.click(screen.getByText("src/new.ts"));
  expect(open).toHaveBeenCalledWith("src/new.ts");
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Undo src/new.ts" }));
  });
  expect(undo.mock.calls).toEqual([[owner, "src/new.ts"]]);
  // The file on screen has its own bar, so alone it isn't listed.
  fireEvent.click(screen.getByRole("button", { name: "Keep src/new.ts" }));
  expect(screen.queryByText(/to review/)).toBeNull();
});

it("keeps every file at once", () => {
  render(<AgentReviewFiles owner={owner} onOpen={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "Keep all files" }));
  expect(screen.queryByText(/to review/)).toBeNull();
});
