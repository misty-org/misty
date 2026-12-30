import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { checkoutFilesChanged } from "@/shared/lib/checkout_updates";
import { ProjectDiffsView } from "./ProjectDiffsView";

const api = vi.hoisted(() => ({
  workingDiff: vi.fn(),
  status: vi.fn(),
  stage: vi.fn(),
  unstage: vi.fn(),
  push: vi.fn(),
  remoteInfo: vi.fn(),
  issues: vi.fn(),
  pullRequests: vi.fn(),
  commits: vi.fn(),
  commitDiff: vi.fn(),
  commitAndPush: vi.fn(),
  inspect: vi.fn(),
  change: vi.fn(),
  hasDirty: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: { ...api, submodules: async () => [] },
  repositoryConflictAPI: api,
  hasPendingChatEditsIn: api.hasDirty,
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
const view = (checkout = "/repo") => (
  <ProjectDiffsView checkout={checkout} repoLabel="repo" defaultBranch="trunk" webUrl={null} />
);
const status = {
  branch: "feature",
  staged: [],
  unstaged: [
    { path: "src/a.ts", status: "M" },
    { path: "src/other.md", status: "M" },
    { path: "data.txt", status: "M" },
  ],
  untracked: ["src/b.ts", "draft.txt"],
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
beforeEach(() => {
  vi.resetAllMocks();
  api.status.mockResolvedValue(status);
  api.workingDiff.mockResolvedValue({ files: [] });
  api.stage.mockResolvedValue("");
});
afterEach(cleanup);

it("keeps a bulk action on the files matching the active search and prevents an implicit commit-all", async () => {
  render(view());
  await screen.findByText("feature");
  fireEvent.change(screen.getByLabelText("Filter files"), { target: { value: ".ts" } });
  fireEvent.change(screen.getByLabelText("Commit message"), {
    target: { value: "Commit only intended paths" },
  });
  expect((button("Commit all") as HTMLButtonElement).disabled).toBe(true);
  fireEvent.keyDown(screen.getByLabelText("Commit message"), { ctrlKey: true, key: "Enter" });
  expect(api.commitAndPush).not.toHaveBeenCalled();
  fireEvent.click(button("Stage all matching files"));
  await waitFor(() =>
    expect(api.stage).toHaveBeenCalledExactlyOnceWith("/repo", ["src/a.ts", "src/b.ts"]),
  );
});
it("shows a change made elsewhere without a refresh or losing the commit message", async () => {
  api.status.mockResolvedValue({ ...status, unstaged: [], untracked: [] });
  render(view());
  await screen.findByText("Working tree is clean.");
  fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "Keep me" } });
  api.status.mockResolvedValue({ ...status, unstaged: [], untracked: ["made.txt"] });
  act(() => checkoutFilesChanged("/repo"));
  await screen.findByText("made.txt");
  expect((screen.getByLabelText("Commit message") as HTMLInputElement).value).toBe("Keep me");
  api.status.mockRejectedValueOnce(new Error("index.lock"));
  await act(async () => checkoutFilesChanged("/repo"));
  expect(screen.getByText("made.txt")).toBeTruthy();
});
it("clears a failed load once a later change can be read", async () => {
  api.status.mockRejectedValueOnce(new Error("busy"));
  render(view());
  await screen.findByRole("alert");
  await act(async () => checkoutFilesChanged("/repo"));
  await screen.findByText("draft.txt");
  expect(screen.queryByRole("alert")).toBeNull();
});
it("toggles a folder without losing the original list or mixing in untracked files", async () => {
  render(view());
  await screen.findByText("feature");
  fireEvent.click(button("Show file tree"));
  const folder = screen.getAllByRole("button", { name: "src" })[0];
  expect(folder.getAttribute("aria-expanded")).toBe("true");
  fireEvent.click(folder);
  expect(screen.queryByRole("button", { name: "src/a.ts" })).toBeNull();
  expect(button("src/b.ts")).toBeTruthy();
  fireEvent.click(folder);
  fireEvent.click(screen.getAllByRole("button", { name: "Stage folder src" })[0]);
  await waitFor(() =>
    expect(api.stage).toHaveBeenCalledExactlyOnceWith("/repo", ["src/a.ts", "src/other.md"]),
  );
  fireEvent.click(button("Show file tree"));
  expect(button("src/a.ts")).toBeTruthy();
});
it("leaves older checkout requests and unsent commit messages behind on navigation", async () => {
  let finish!: (value: typeof status) => void;
  api.status.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const panel = render(view("/old"));
  fireEvent.change(screen.getByLabelText("Commit message"), {
    target: { value: "For the other repo" },
  });
  panel.rerender(view("/new"));
  await screen.findByText("feature");
  await act(async () => finish({ ...status, branch: "old-branch" }));
  expect(screen.queryByText("old-branch")).toBeNull();
  expect((screen.getByLabelText("Commit message") as HTMLTextAreaElement).value).toBe("");
});
it("sends an explicit staged-only request when there is an index selection", async () => {
  api.status.mockResolvedValue({ ...status, staged: [{ path: "done.ts", status: "A" }] });
  render(view());
  await screen.findByText("feature");
  fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "My change" } });
  fireEvent.click(button("Commit staged (1)"));
  await waitFor(() =>
    expect(api.commitAndPush).toHaveBeenCalledExactlyOnceWith(
      "/repo",
      "My change",
      false,
      "staged",
    ),
  );
});

it("keeps a selected untracked file with no preview distinct from a clean checkout", async () => {
  render(view());
  await screen.findByText("feature");
  fireEvent.click(button("draft.txt"));
  expect(screen.getByText("No text preview available")).toBeTruthy();
  expect(screen.queryByText("No changes to review")).toBeNull();
  expect(screen.getByText("1 file changed in repo")).toBeTruthy();
  fireEvent.click(button("Refresh diffs"));
  await waitFor(() => expect(api.status).toHaveBeenCalledTimes(2));
  expect(screen.getByText("1 file changed in repo")).toBeTruthy();
});

it("opens the correct side of a partially staged file even when its net change is zero", async () => {
  const path = "two-sides.bin";
  const entry = { path, status: "M" };
  api.status.mockResolvedValue({ ...status, staged: [entry], unstaged: [entry], untracked: [] });
  api.workingDiff.mockImplementation(async (_root, side) => ({
    files:
      side === "all"
        ? []
        : [
            {
              path,
              added: 0,
              removed: 0,
              patch: side === "staged" ? "new file mode 100644" : "deleted file mode 100644",
            },
          ],
  }));
  render(view());
  await screen.findByText("feature");
  const [staged, working] = await screen.findAllByRole("button", { name: path });
  fireEvent.click(staged);
  expect(screen.getByText("Empty file added")).toBeTruthy();
  expect(staged.getAttribute("aria-pressed")).toBe("true");
  expect(working.getAttribute("aria-pressed")).toBe("false");
  fireEvent.click(working);
  expect(screen.getByText("Empty file deleted")).toBeTruthy();
  expect(staged.getAttribute("aria-pressed")).toBe("false");
  expect(working.getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(button("All changes (1)"));
  expect(screen.queryByText("Empty file deleted")).toBeNull();
});

it("allows a failed push to be retried without a second commit", async () => {
  api.commitAndPush.mockRejectedValueOnce({ pushError: "Remote unavailable" });
  api.push.mockResolvedValueOnce("");
  render(view());
  await screen.findByText("feature");
  fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "Saved once" } });
  fireEvent.click(button("Commit all and push"));
  await screen.findByText("Remote unavailable");
  expect((screen.getByLabelText("Commit message") as HTMLTextAreaElement).value).toBe("");
  fireEvent.click(button("Push branch"));
  await waitFor(() => expect(screen.queryByText("Remote unavailable")).toBeNull());
  expect(api.commitAndPush).toHaveBeenCalledOnce();
  expect(api.push).toHaveBeenCalledExactlyOnceWith("/repo");
});

it("keeps the literal path for staging after a composed macOS search", async () => {
  const path = "src/Café.ts".normalize("NFD");
  api.status.mockResolvedValue({
    ...status,
    unstaged: [{ path, status: "M" }],
    untracked: ["other.bin"],
  });
  render(view());
  await screen.findByText("feature");
  fireEvent.change(screen.getByLabelText("Filter files"), { target: { value: "CAFÉ" } });
  fireEvent.click(button("Stage " + path));
  expect(api.stage).toHaveBeenCalledExactlyOnceWith("/repo", [path]);
});

it("preserves the filter and unsent message across workspace history and graph navigation", async () => {
  api.commits.mockResolvedValue([
    {
      sha: "tip",
      shortSha: "tip",
      subject: "Merge workspace",
      author: "Alex",
      dateIso: "",
      parentIds: ["left", "right"],
      decorations: "HEAD -> refs/heads/work",
    },
    {
      sha: "left",
      shortSha: "left",
      subject: "First edit",
      author: "Alex",
      dateIso: "",
      parentIds: [],
    },
    {
      sha: "right",
      shortSha: "right",
      subject: "Second edit",
      author: "Taylor",
      dateIso: "",
      parentIds: [],
    },
  ]);
  api.commitDiff.mockResolvedValue({ files: [] });
  render(
    <ProjectDiffsView
      checkout="/review"
      repoLabel="repo"
      webUrl={null}
      defaultBranch="main"
      workspaceReview
    />,
  );
  await screen.findByText("feature");
  fireEvent.change(screen.getByLabelText("Commit message"), {
    target: { value: "My unfinished change" },
  });
  fireEvent.change(screen.getByLabelText("Filter files"), { target: { value: "src/" } });
  fireEvent.click(button("History"));
  await screen.findByRole("group", { name: "Commit graph" });
  expect(api.commitDiff).toHaveBeenLastCalledWith("/review", "tip", 1);
  expect(screen.getByLabelText("Compare against merge parent")).toBeTruthy();
  fireEvent.click(button("View parent right"));
  expect(api.commitDiff).toHaveBeenLastCalledWith("/review", "right");
  fireEvent.click(button("Back to changes"));
  expect((screen.getByLabelText("Commit message") as HTMLTextAreaElement).value).toBe(
    "My unfinished change",
  );
  expect((screen.getByLabelText("Filter files") as HTMLInputElement).value).toBe("src/");
  expect(api.commitAndPush).not.toHaveBeenCalled();
});

it("opens pull requests and issues in Tasks when linked to a team", async () => {
  const opened: string[] = [];
  const onOpen = (event: Event) => {
    const detail = (event as CustomEvent<{ route: string }>).detail;
    if (detail?.route) opened.push(detail.route);
  };
  window.addEventListener("misty:open-route", onOpen);
  try {
    render(
      <ProjectDiffsView
        workspaceReview
        spaceId="team"
        trackerProject={{
          id: "proj-1",
          space_id: "team",
          name: "App",
          key: "APP",
          description: "",
          position: 0,
          role: "admin",
          private: false,
          is_default: false,
          member_count: 1,
          task_count: 0,
          done_count: 0,
          can_manage: true,
          revision: 1,
          owner_user_id: "u1",
          repository_url: "git@github.com:org/review.git",
          repository_default_branch: "trunk",
          created_at: "2026-01-01T00:00:00Z",
          updated_at: "2026-01-01T00:00:00Z",
        }}
        checkout="/review"
        repoLabel="repo"
        defaultBranch="trunk"
        webUrl={null}
      />,
    );
    await screen.findByText("feature");
    fireEvent.click(button("Pull requests"));
    fireEvent.click(button("Issues"));
    expect(api.remoteInfo).not.toHaveBeenCalled();
    expect(api.pullRequests).not.toHaveBeenCalled();
    expect(api.issues).not.toHaveBeenCalled();
    expect(opened).toEqual([
      "/spaces/team/tasks?team=proj-1&surface=prs",
      "/spaces/team/tasks?team=proj-1&surface=issues",
    ]);
  } finally {
    window.removeEventListener("misty:open-route", onOpen);
  }
});

it("separates unmerged and untracked U entries, keeps conflicts out of bulk writes and drops a resolved selection", async () => {
  const path = "src/conflicting path.ts";
  const conflict = { path, status: "U" };
  api.status.mockResolvedValue({ ...status, unstaged: [conflict, ...status.unstaged] });
  const patch = [
    "diff --git a/file b/file",
    "--- a/file",
    "+++ b/file",
    "@@ -1 +1,5 @@",
    "+<<<<<<< HEAD",
    " current contents",
    "+=======",
    "+incoming contents",
    "+>>>>>>> topic",
  ].join("\n");
  api.workingDiff.mockResolvedValue({ files: [{ path, added: 4, removed: 0, patch }] });
  render(view());
  expect(await screen.findByText("Conflicts (1)")).toBeTruthy();
  expect(screen.getAllByText("Unmerged")).toHaveLength(1);
  fireEvent.click(button(path));
  expect(await screen.findByText("incoming contents")).toBeTruthy();
  expect(screen.getByText("current contents")).toBeTruthy();
  expect(api.workingDiff).toHaveBeenCalledTimes(1);
  expect(api.stage).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Stage " + path })).toBeNull();
  expect(screen.queryByRole("button", { name: "Resolve " + path })).toBeNull();
  expect(api.stage).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "unfinished" } });
  fireEvent.keyDown(screen.getByLabelText("Commit message"), { key: "Enter", metaKey: true });
  expect(api.commitAndPush).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Filter files"), { target: { value: "draft.txt" } });
  expect(screen.queryByText("incoming contents")).toBeNull();
  fireEvent.click(button("Show all conflicts"));
  fireEvent.click(button("Show file tree"));
  expect(screen.queryByRole("button", { name: "Stage all conflicts files" })).toBeNull();
  expect(screen.getAllByRole("button", { name: "Stage folder src" })).toHaveLength(2);
  fireEvent.click(button("src/conflicting path.ts"));
  expect(await screen.findByText("current contents")).toBeTruthy();
  api.status.mockResolvedValue({
    ...status,
    unstaged: [{ path, status: "M" }, ...status.unstaged],
  });
  fireEvent.click(button("Stage all"));
  await waitFor(() =>
    expect(api.stage).toHaveBeenCalledExactlyOnceWith("/repo", [
      ...status.unstaged.map(({ path }) => path),
      ...status.untracked,
    ]),
  );
  await waitFor(() => expect(screen.queryByLabelText("Conflict review")).toBeNull());
  expect((screen.getByLabelText("Commit message") as HTMLTextAreaElement).value).toBe("unfinished");
});

it("keeps staging one unmerged file deliberate and scoped to its exact path", async () => {
  const path = "docs/one [draft].md";
  api.status.mockResolvedValue({
    ...status,
    unstaged: [
      { path, status: "U" },
      { path: "docs/other.md", status: "U" },
    ],
  });
  api.inspect.mockResolvedValue({ kind: "both_added", text: "edited", revision: "initial" });
  api.change.mockResolvedValue(null);
  render(
    <ProjectDiffsView
      checkout="/repo"
      workspaceAccount="owner"
      spaceId="space"
      repoLabel="repo"
      defaultBranch="trunk"
      webUrl={null}
    />,
  );
  await screen.findByText("Conflicts (2)");
  expect(api.inspect).not.toHaveBeenCalled();
  fireEvent.click(button("Resolve " + path));
  fireEvent.click(await screen.findByRole("button", { name: "Mark as resolved" }));
  expect(api.change).not.toHaveBeenCalled();
  fireEvent.click(button("Cancel"));
  expect(api.change).not.toHaveBeenCalled();
  fireEvent.click(button("Mark as resolved"));
  fireEvent.click(button("Stage file"));
  await waitFor(() =>
    expect(api.change).toHaveBeenCalledExactlyOnceWith(
      { account: "owner", folder: "/repo", path },
      "initial",
      { action: "mark_resolved" },
    ),
  );
  expect(api.stage).not.toHaveBeenCalled();
  expect(api.commitAndPush).not.toHaveBeenCalled();
});

it("reads only a selected workspace conflict under the current account and root, with no fallback read for binary files", async () => {
  const path = "a small binary.dat";
  api.status.mockResolvedValue({ ...status, unstaged: [{ path, status: "U" }], untracked: [] });
  const readFile = vi.fn().mockResolvedValue({ kind: "binary", truncated: false, text: null });
  render(
    <ProjectDiffsView
      workspaceReview
      workspaceAccount="account"
      checkout="/linked"
      readConflictFile={readFile}
      repoLabel="repo"
      defaultBranch="trunk"
      webUrl={null}
    />,
  );
  await screen.findByText("Conflicts (1)");
  expect(readFile).not.toHaveBeenCalled();
  expect(screen.queryByText("No changes to review")).toBeNull();
  fireEvent.click(button("Review conflicts"));
  expect(await screen.findByText(/Binary files have no text conflicts/)).toBeTruthy();
  expect(readFile).toHaveBeenCalledExactlyOnceWith({ account: "account", root: "/linked" }, path);
  expect(api.workingDiff).toHaveBeenCalledTimes(1);
  expect(api.stage).not.toHaveBeenCalled();
});

it("tours Workbench patches without staging, opening an agent or reading another checkout", async () => {
  const path = "src/a.ts";
  const patch = [
    "diff --git a/src/a.ts b/src/a.ts",
    "--- a/src/a.ts",
    "+++ b/src/a.ts",
    "@@ -1 +1 @@",
    "-before",
    "+after",
    "",
  ].join("\n");
  api.workingDiff.mockResolvedValue({ files: [{ path, patch, added: 1, removed: 1 }] });
  render(
    <ProjectDiffsView
      checkout="/review"
      repoLabel="repo"
      defaultBranch="trunk"
      webUrl={null}
      workspaceReview
    />,
  );
  fireEvent.click(await screen.findByRole("button", { name: "Guided diff tour" }));
  expect(screen.getByRole("dialog", { name: "Guided diff tour" })).toBeTruthy();
  expect(screen.getByText("Stop 1 of 1")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Use agent guide" })).toBeNull();
  fireEvent.click(button("Finish tour"));
  expect(api.stage).not.toHaveBeenCalled();
  expect(api.commitAndPush).not.toHaveBeenCalled();
  expect(api.workingDiff.mock.calls.every(([checkout]) => checkout === "/review")).toBe(true);
});
