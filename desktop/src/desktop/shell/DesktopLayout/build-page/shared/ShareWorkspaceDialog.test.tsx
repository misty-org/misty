import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces";
import { testWorkspace } from "./shared.test_fixtures";
import { ShareWorkspaceDialog } from "./ShareWorkspaceDialog";

vi.mock("@/features/agents", () => ({ useSignedInEngines: () => ["codex"] }));
vi.mock("@/features/agents/engine_catalog", () => ({ engineDisplayName: (id: string) => id }));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/catalog", () => ({
  useSpaceWorkspaces: () => ({ items: [] }),
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_folder", () => ({
  pickWorkspaceFolder: vi.fn(),
  useWorkspaceFolders: () => ({}),
}));
const share = vi.hoisted(() => ({
  create: vi.fn(),
  found: {} as Record<string, unknown>,
  again: vi.fn(),
}));
vi.mock("./share_workspace", () => ({
  createSharedWorkspace: share.create,
  useShareSuggestion: () => ({ ...share.found, again: share.again }),
  useShareableChats: () => [
    { id: "one", title: "Fix the login", about: "Claude Code" },
    { id: "two", title: "Private plans", about: "Codex" },
  ],
}));

const suggestion = {
  name: "shop",
  repoUrl: "https://example.org/shop.git",
  baseBranch: "main",
  branches: ["next"],
  branch: "misty/shared/shop",
  setup: [{ argv: ["npm", "ci"] }],
  canPush: true,
  pushProblem: null,
};
const onShared = vi.fn();
const show = () =>
  render(
    <ShareWorkspaceDialog
      account="ana"
      scope="scope"
      space={{ id: "s", name: "Bakery" } as Space}
      start={{ workspaceId: "local", name: "Shop", folder: "/shop" }}
      onClose={vi.fn()}
      onShared={onShared}
    />,
  );
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;

beforeEach(() => {
  share.found = { suggestion };
  share.create.mockReset().mockResolvedValue(testWorkspace());
  share.again.mockReset();
  onShared.mockReset();
});
afterEach(cleanup);

it("shares no chat unless it was picked, and says who can read it", async () => {
  show();
  expect(screen.getByText(/Nobody sees your earlier chats/)).toBeTruthy();
  expect(screen.getByText("misty/shared/shop")).toBeTruthy();
  fireEvent.click(button("Share"));
  await waitFor(() => expect(onShared).toHaveBeenCalledWith(testWorkspace()));
  expect(share.create).toHaveBeenCalledExactlyOnceWith({
    account: "ana",
    spaceId: "s",
    name: "Shop",
    repo_url: "https://example.org/shop.git",
    base_branch: "main",
    branch: "misty/shared/shop",
    setup: [{ argv: ["npm", "ci"] }],
    engine_id: "codex",
    chats: [],
  });
});

it("includes the picked chat with a clear warning", async () => {
  show();
  fireEvent.click(screen.getByRole("checkbox", { name: /Fix the login/ }));
  expect(screen.getByText(/Everyone in Bakery can read every message/)).toBeTruthy();
  fireEvent.click(button("Share"));
  await waitFor(() => expect(share.create).toHaveBeenCalledOnce());
  expect(share.create.mock.calls[0]![0].chats).toEqual([
    { id: "one", title: "Fix the login", about: "Claude Code" },
  ]);
});

it("doesn't share steps that only a shell could run", () => {
  show();
  fireEvent.change(screen.getByLabelText("Setup steps"), {
    target: { value: "npm ci && npm test" },
  });
  expect(screen.getByText(/can’t run as one program/)).toBeTruthy();
  expect(button("Share").disabled).toBe(true);
});

it("doesn't share a project this person can't push to", () => {
  share.found = {
    suggestion: { ...suggestion, canPush: false, pushProblem: "You can only read it." },
  };
  show();
  expect(screen.getByText("You can only read it.")).toBeTruthy();
  expect(button("Share").disabled).toBe(true);
});

it("keeps the form when sharing fails", async () => {
  share.create.mockRejectedValue(new Error("This Space has too many workspaces."));
  show();
  fireEvent.click(button("Share"));
  expect(await screen.findByText("This Space has too many workspaces.")).toBeTruthy();
  expect(button("Share").disabled).toBe(false);
  expect(onShared).not.toHaveBeenCalled();
});

it("says there is no remote, and looks again", () => {
  share.found = {
    problem: { title: "This project has no Git remote", line: "Add one.", final: false },
  };
  show();
  expect(screen.getByText("This project has no Git remote")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Share" })).toBeNull();
  fireEvent.click(button("Try again"));
  expect(share.again).toHaveBeenCalledOnce();
});
