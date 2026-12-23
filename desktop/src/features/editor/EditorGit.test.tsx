import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as MistyUi from "@misty/ui";

const notify = vi.hoisted(() => vi.fn());
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof MistyUi>()),
  notify,
  DiffView: ({ input, headerActions }: { input: { after?: string }; headerActions?: unknown }) => (
    <div>
      <pre>{input.after}</pre>
      {headerActions as never}
    </div>
  ),
}));

import { checkoutChanged } from "@/shared/lib/checkout_updates";
import EditorDiffTabInner from "./EditorDiffTabInner";
import { EditorGitManagerDialog } from "./EditorGitManagerDialog";
import { EditorHistoryBlock } from "./EditorHistoryBlock";
import type { ProjectAccessClient } from "./project_access";

const result = { conflictedFiles: [], paused: false };
const commit = {
  sha: "a".repeat(40),
  shortSha: "aaaaaaa",
  subject: "Add search",
  author: "Me",
  dateIso: "2026-12-01T00:00:00Z",
  parentIds: [],
  decorations: "",
  body: "",
};
const branch = (name: string, current = false) => ({
  name,
  localName: name,
  remote: false,
  current,
  occupied: false,
  oid: commit.sha,
});

function fakeAccess(overrides: Record<string, unknown> = {}) {
  const calls = {
    target: { kind: "local", account: "acc", root: "/repo" },
    gitAvailability: vi.fn(async () => ({ installed: true })),
    gitStatus: vi.fn(async () => ({ branch: "main", entries: [] })),
    gitCommits: vi.fn(async () => [commit]),
    gitRecoveryList: vi.fn(async () => [
      { id: "p1", action: "Reset (hard) to abc", createdAtMs: 1, branch: "main", headOid: "b" },
    ]),
    gitBranches: vi.fn(async () => ({
      current: "main",
      upstream: null,
      head: commit.sha,
      branches: [branch("main", true), branch("topic")],
    })),
    gitStashList: vi.fn(async () => []),
    gitTagsList: vi.fn(async () => []),
    gitRemotesList: vi.fn(async () => []),
    gitBisectStatus: vi.fn(async () => null),
    gitWorktreeList: vi.fn(async () => []),
    gitSubmodulesList: vi.fn(async () => []),
    gitLfsStatus: vi.fn(async () => null),
    gitLostCommits: vi.fn(async () => []),
    gitPreviewAction: vi.fn(async (preview: { kind: string }) => ({
      title: `Preview ${preview.kind}`,
      summary: "What happens",
      affectedCommits: [],
      warnings: [],
      createsRecoveryPoint: true,
      changesFiles: false,
      token: "seen",
    })),
    gitPushSafe: vi.fn(async () => result),
    gitRecoveryUndo: vi.fn(async () => result),
    gitMerge: vi.fn(async () => result),
    gitCherryPick: vi.fn(async () => result),
    ...overrides,
  };
  return calls as typeof calls & ProjectAccessClient;
}

function showHistory(access: ProjectAccessClient, pending = false) {
  render(
    <EditorHistoryBlock
      access={access}
      root="/repo"
      onSelectCommit={() => {}}
      onOpenGitManager={() => {}}
      hasPendingEdits={() => pending}
    />,
  );
}

beforeEach(() => notify.mockClear());
afterEach(cleanup);

describe("Git in Editor", () => {
  it("force pushes only what the preview showed", async () => {
    const access = fakeAccess();
    showHistory(access);
    fireEvent.click(await screen.findByRole("button", { name: "Force push" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("What happens");
    fireEvent.click(within(dialog).getByRole("button", { name: "Force push" }));
    await waitFor(() =>
      expect(access.gitPushSafe).toHaveBeenCalledWith(
        expect.objectContaining({ forceWithLease: true, expectedRemoteSha: "seen" }),
      ),
    );
  });

  it("previews Undo from the History menu and sends back what it showed", async () => {
    const access = fakeAccess();
    showHistory(access);
    await screen.findByText("Add search");
    fireEvent.keyDown(screen.getByRole("button", { name: "Undo a Git action" }), { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitem", { name: /Undo: Reset/ }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("What happens");
    expect(access.gitRecoveryUndo).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(access.gitRecoveryUndo).toHaveBeenCalledWith("p1", "seen"));
  });

  it("won't run an action the preview says is blocked", async () => {
    const access = fakeAccess({
      gitPreviewAction: vi.fn(async () => ({
        title: "Force push",
        summary: "",
        affectedCommits: [],
        warnings: [],
        createsRecoveryPoint: false,
        changesFiles: false,
        blocked: "Finish the merge first.",
      })),
    });
    showHistory(access);
    fireEvent.click(await screen.findByRole("button", { name: "Force push" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("Finish the merge first.");
    const confirm = within(dialog).getByRole("button", { name: "Force push" });
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
  });

  it("searches the whole history", async () => {
    const access = fakeAccess();
    showHistory(access);
    await screen.findByText("Add search");
    fireEvent.change(screen.getByLabelText("Search all commits"), { target: { value: "fix" } });
    await waitFor(() =>
      expect(access.gitCommits).toHaveBeenLastCalledWith(
        expect.objectContaining({ search: "fix", offset: 0 }),
      ),
    );
  });

  it("offers cherry-pick from a commit, and stops while the editor has unsaved changes", async () => {
    const access = fakeAccess();
    showHistory(access, true);
    fireEvent.contextMenu(await screen.findByText("Add search"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Cherry-pick" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("What happens");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cherry-pick" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        message: "Save or discard open editor changes first.",
      }),
    );
    expect(access.gitCherryPick).not.toHaveBeenCalled();
  });

  it("continues or stops a paused merge", async () => {
    const access = fakeAccess({
      gitStatus: vi.fn(async () => ({ branch: "main", entries: [], unfinished: "merge" })),
      gitContinue: vi.fn(async () => ({ ...result, outcome: "The merge is done." })),
    });
    showHistory(access);
    fireEvent.click(await screen.findByRole("button", { name: "Continue" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        expect.objectContaining({ message: "The merge is done." }),
      ),
    );
  });

  it("merges with the chosen style, and reads everything again after a failure", async () => {
    const access = fakeAccess({
      gitMerge: vi.fn(async () => {
        throw new Error("Commit or stash your changes first.");
      }),
    });
    render(<EditorGitManagerDialog open access={access} root="/repo" onClose={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Merge" }));
    fireEvent.click(await screen.findByRole("radio", { name: "Squash" }));
    await waitFor(() =>
      expect(access.gitPreviewAction).toHaveBeenLastCalledWith(
        expect.objectContaining({ kind: "merge", source: "topic", squash: true }),
      ),
    );
    const reads = access.gitBranches.mock.calls.length;
    const confirm = await screen.findByRole("button", { name: "Squash" });
    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(confirm);
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        tone: "error",
        message: "Commit or stash your changes first.",
      }),
    );
    expect(access.gitMerge).toHaveBeenCalledWith(
      "topic",
      expect.objectContaining({ squash: true }),
    );
    await waitFor(() => expect(access.gitBranches.mock.calls.length).toBeGreaterThan(reads));
  });

  it("looks for lost commits only when they are on screen", async () => {
    const access = fakeAccess();
    render(<EditorGitManagerDialog open access={access} root="/repo" onClose={() => {}} />);
    await screen.findByText(/Local branches/);
    act(() => checkoutChanged("/repo"));
    await waitFor(() => expect(access.gitBranches).toHaveBeenCalledTimes(2));
    expect(access.gitLostCommits).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("radio", { name: "Lost commits" }));
    await screen.findByText("No lost commits");
    expect(access.gitLostCommits).toHaveBeenCalledTimes(1);
  });

  it("shows the commit a bisect found", async () => {
    const access = fakeAccess({
      gitBisectStatus: vi.fn(async () => ({
        active: true,
        currentSha: "aaaaaaa",
        currentSubject: "Add search",
        logLines: [],
        message: "Found it. aaaaaaa Add search is the first bad commit.",
        culprit: commit.sha,
      })),
    });
    render(
      <EditorGitManagerDialog
        open
        initialTab="bisect"
        access={access}
        root="/repo"
        onClose={() => {}}
      />,
    );
    await screen.findByText(/is the first bad commit/);
    expect(screen.queryByRole("button", { name: "Mark bad" })).toBeNull();
    expect(screen.getByRole("button", { name: "End bisect" })).toBeTruthy();
  });

  it("reads a file's diff again after a change and opens it from the opened folder", async () => {
    let after = "one";
    const access = fakeAccess({
      gitFileDiff: vi.fn(async () => ({
        path: "app/a.ts",
        prefix: "app/",
        before: "",
        after,
        patch: "",
      })),
    });
    const open = vi.fn();
    const tab = { id: "f", kind: "file", path: "app/a.ts", staged: false, label: "a.ts" } as const;
    render(
      <EditorDiffTabInner tab={tab} access={access} onSelectCommit={() => {}} onOpenFile={open} />,
    );
    await screen.findByText("one");
    after = "two";
    act(() => checkoutChanged("/repo"));
    await screen.findByText("two");
    fireEvent.click(screen.getByRole("button", { name: "Open file" }));
    expect(open).toHaveBeenCalledWith("a.ts");
  });
});
