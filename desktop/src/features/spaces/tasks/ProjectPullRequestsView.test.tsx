import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";

const api = vi.hoisted(() => ({
  trackerPullRequest: vi.fn(),
  pullRequests: vi.fn(),
  reviewThreads: vi.fn(),
  reviewThreadAction: vi.fn(),
  mergeOptions: vi.fn(),
  mergePullRequest: vi.fn(),
  commentPullRequest: vi.fn(),
  transitionPullRequest: vi.fn(),
  pullRequestDiff: vi.fn(),
  viewedPage: vi.fn(),
  setViewed: vi.fn(),
  lineComment: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
const request = (number: number, headSha = "1234abcd".repeat(5)) => ({
  number,
  headSha,
  title: "Review item " + number,
  headRef: "branch-" + number,
  author: "author",
  state: "OPEN",
  isDraft: false,
  baseRef: "main",
  url: "",
  checks: [],
  reviewComments: [],
});
const view = (
  <ProjectPullRequestsView
    checkout="/temp/fixture"
    repoLabel="fixture"
    defaultBranch="main"
    webUrl="https://github.com/example/fixture"
  />
);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const draft = () => screen.getByPlaceholderText("Leave a comment") as HTMLTextAreaElement;

beforeEach(() => {
  vi.resetAllMocks();
  api.pullRequests.mockResolvedValue([request(1), request(2)]);
  api.mergeOptions.mockResolvedValue({
    viewerDefaultMergeMethod: "SQUASH",
    squashMergeAllowed: true,
    rebaseMergeAllowed: true,
    mergeCommitAllowed: false,
  });
  api.mergePullRequest.mockResolvedValue("merged");
});
afterEach(cleanup);

it("passes the exact reviewed head, selected method and checkout after explicit confirmation", async () => {
  render(view);
  fireEvent.click(await screen.findByRole("button", { name: "Merge #1" }));
  const dialog = within(await screen.findByRole("dialog"));
  expect(api.mergePullRequest).not.toHaveBeenCalled();
  fireEvent.click(await dialog.findByRole("radio", { name: "Rebase" }));
  fireEvent.click(dialog.getByRole("button", { name: "Merge" }));
  await waitFor(() =>
    expect(api.mergePullRequest).toHaveBeenCalledExactlyOnceWith(
      "/temp/fixture",
      1,
      false,
      "rebase",
      request(1).headSha,
    ),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("keeps comment drafts separate and sends only the selected draft", async () => {
  render(view);
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.change(draft(), { target: { value: "First draft" } });
  fireEvent.click(button(/Review item 2/));
  expect(draft().value).toBe("");
  fireEvent.change(draft(), { target: { value: "Second draft" } });
  fireEvent.click(button("Post comment"));
  await waitFor(() =>
    expect(api.commentPullRequest).toHaveBeenCalledExactlyOnceWith(
      "/temp/fixture",
      2,
      "Second draft",
    ),
  );
  fireEvent.click(button(/Review item 1/));
  expect(draft().value).toBe("First draft");
});

it("invalidates the open confirmation if an outstanding refresh changes the head", async () => {
  render(view);
  await screen.findByRole("button", { name: "Merge #1" });
  let finish!: (prs: ReturnType<typeof request>[]) => void;
  api.pullRequests.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  fireEvent.click(button("Refresh pull request"));
  fireEvent.click(button("Merge #1"));
  await screen.findByRole("radio", { name: "Rebase" });
  finish([request(1, "abcd5678".repeat(5))]);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.mergePullRequest).not.toHaveBeenCalled();
});

it("keeps the layout but discards stale patches when changing tabs in Files", async () => {
  let fail!: (cause: Error) => void;
  api.pullRequestDiff
    .mockReturnValueOnce(
      new Promise((_resolve, reject) => {
        fail = reject;
      }),
    )
    .mockResolvedValue({ files: [] });
  render(view);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  expect(api.pullRequestDiff).toHaveBeenCalledExactlyOnceWith("/temp/fixture", 1);
  fireEvent.click(button("Unified diff"));
  fireEvent.click(button(/Review item 2/));
  expect(api.pullRequestDiff).toHaveBeenLastCalledWith("/temp/fixture", 2);
  await screen.findByText("No changed files in this pull request");
  fail(new Error("old revision"));
  await waitFor(() => expect(screen.queryByText("old revision")).toBeNull());
  expect(button("Unified diff").getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(button("Close #2"));
  expect(api.pullRequestDiff).toHaveBeenLastCalledWith("/temp/fixture", 1);
});
const githubRequest = (number: number) => ({
  ...request(number),
  url: "https://github.com/example/fixture/pull/" + number,
});
const discussion = {
  id: "review-1",
  path: "src/index.ts",
  line: 18,
  left: false,
  resolved: false,
  comments: [{ id: "45", author: "Reviewer", body: "Test coverage?" }],
};
const page = { threads: [discussion], next: null };

it("expands code discussions on demand and submits to the exact thread, never a top-level comment", async () => {
  api.pullRequests.mockResolvedValue([githubRequest(1), githubRequest(2)]);
  api.reviewThreads.mockResolvedValue(page);
  api.reviewThreadAction.mockResolvedValue(undefined);
  render(view);
  const open = await screen.findByRole("button", { name: /Review threads/ });
  expect(api.reviewThreads).not.toHaveBeenCalled();
  fireEvent.click(open);
  fireEvent.click(await screen.findByRole("button", { name: "Reply" }));
  const input = screen.getByPlaceholderText("Reply to this discussion");
  fireEvent.change(input, { target: { value: "  Tested locally.  " } });
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
  api.reviewThreads.mockRejectedValueOnce(Error("offline"));
  fireEvent.click(button("Post reply"));
  await screen.findByText(/Reply posted/);
  expect(api.reviewThreadAction).toHaveBeenCalledExactlyOnceWith(
    "/temp/fixture",
    {
      number: 1,
      headSha: githubRequest(1).headSha,
      url: githubRequest(1).url,
      cursor: null,
    },
    "review-1",
    { kind: "reply", body: "Tested locally." },
  );
  expect(api.commentPullRequest).not.toHaveBeenCalled();
  expect(screen.queryByPlaceholderText("Reply to this discussion")).toBeNull();
  fireEvent.click(button("Resolve thread"));
  await screen.findByRole("button", { name: "Reopen thread" });
  expect(api.reviewThreadAction.mock.lastCall?.[3]).toEqual({ kind: "resolve" });
});
it("keeps replies bound to the reviewed PR even after a late previous post completes", async () => {
  api.pullRequests.mockResolvedValue([githubRequest(1), githubRequest(2)]);
  api.reviewThreads.mockResolvedValue(page);
  let complete!: () => void;
  api.reviewThreadAction.mockReturnValueOnce(
    new Promise<void>((resolve) => {
      complete = resolve;
    }),
  );
  render(view);
  const expand = async () =>
    fireEvent.click(await screen.findByRole("button", { name: /Review threads/ }));
  const composer = () =>
    screen.getByPlaceholderText("Reply to this discussion") as HTMLTextAreaElement;
  await expand();
  fireEvent.click(await screen.findByRole("button", { name: "Reply" }));
  fireEvent.change(composer(), { target: { value: "First draft" } });
  fireEvent.click(button("Post reply"));
  fireEvent.click(button(/Review item 2/));
  await expand();
  fireEvent.click(await screen.findByRole("button", { name: "Reply" }));
  expect(composer().value).toBe("");
  fireEvent.click(button(/Review item 1/));
  await expand();
  await screen.findByPlaceholderText("Reply to this discussion");
  expect(composer().value).toBe("First draft");
  fireEvent.change(composer(), { target: { value: "Newer draft" } });
  complete();
  await waitFor(() => expect(composer().value).toBe("Newer draft"));
  expect(api.reviewThreadAction).toHaveBeenCalledTimes(1);
});

it("starts a workspace from the selected PR without switching the checkout", async () => {
  const onStartWorkspace = vi.fn();
  render(<ProjectPullRequestsView {...view.props} onStartWorkspace={onStartWorkspace} />);
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.click(button(/Review item 2/));
  fireEvent.click(button("Start workspace from pull request"));
  expect(onStartWorkspace).toHaveBeenCalledExactlyOnceWith(request(2));
  expect(api.mergePullRequest).not.toHaveBeenCalled();
});

const changedFiles = {
  files: ["src/one.png", "src/two.png"].map((path) => ({
    path,
    patch: "Binary files a/" + path + " and b/" + path + " differ",
    added: 0,
    removed: 0,
  })),
};
const progress = {
  viewer: "viewer-1",
  baseSha: "ba".repeat(20),
  files: { "src/one.png": true, "src/two.png": false },
  next: null,
};

async function openFiles() {
  api.pullRequests.mockResolvedValue([githubRequest(1), githubRequest(2)]);
  api.pullRequestDiff.mockResolvedValue(changedFiles);
  render(view);
  const tab = await screen.findByRole("radio", { name: "Files" });
  expect(api.viewedPage).not.toHaveBeenCalled();
  fireEvent.click(tab);
}
const checkbox = (name: string | RegExp) => screen.getByRole("checkbox", { name });
const binaries = () => screen.queryAllByText("Binary file changed");

it("retrieves all file pages and folds or reopens only after a confirmed write", async () => {
  api.viewedPage
    .mockResolvedValueOnce({ ...progress, files: { "src/one.png": true }, next: "cursor2" })
    .mockResolvedValueOnce({ ...progress, files: { "src/two.png": false } });
  let finish!: () => void;
  api.setViewed
    .mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
    )
    .mockResolvedValue(undefined);
  await openFiles();
  await screen.findByText("1/2 viewed");
  expect(binaries()).toHaveLength(1);
  const mark = checkbox("Mark src/two.png as viewed");
  mark.focus();
  fireEvent.click(mark);
  fireEvent.click(mark);
  expect(api.setViewed).toHaveBeenCalledExactlyOnceWith(
    "/temp/fixture",
    { number: 1, headSha: githubRequest(1).headSha, url: githubRequest(1).url, cursor: "cursor2" },
    { viewer: progress.viewer, baseSha: progress.baseSha, path: "src/two.png", viewed: true },
  );
  expect(mark.getAttribute("aria-busy")).toBe("true");
  expect(binaries()).toHaveLength(1);
  finish();
  await screen.findByText("2/2 viewed");
  await waitFor(() => expect(binaries()).toHaveLength(0));
  expect(document.activeElement).toBe(checkbox("Unmark src/two.png as viewed"));
  fireEvent.click(checkbox("Unmark src/one.png as viewed"));
  await screen.findByText("1/2 viewed");
  await waitFor(() => expect(binaries()).toHaveLength(1));
  expect(api.setViewed.mock.lastCall?.[1].cursor).toBeNull();
  expect(api.setViewed.mock.lastCall?.[2].viewed).toBe(false);
});

it("respects manual folds and never lets a late response overwrite a new PR", async () => {
  api.viewedPage.mockResolvedValue(progress);
  let finish!: () => void;
  api.setViewed.mockImplementation(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
  );
  await openFiles();
  await screen.findByText("1/2 viewed");
  fireEvent.click(checkbox("Mark src/two.png as viewed"));
  fireEvent.click(button("Collapse all files"));
  fireEvent.click(button("Expand all files"));
  finish();
  await screen.findByText("2/2 viewed");
  expect(binaries()).toHaveLength(2);
  fireEvent.click(checkbox("Unmark src/one.png as viewed"));
  fireEvent.click(button(/Review item 2/));
  await screen.findByText("1/2 viewed");
  finish();
  await waitFor(() =>
    expect(checkbox("Unmark src/one.png as viewed").getAttribute("aria-busy")).toBe("false"),
  );
  expect(screen.queryByText("0/2 viewed")).toBeNull();
});

it("keeps the diff usable on mixed account pages and allows a fresh read after write failure", async () => {
  api.viewedPage
    .mockResolvedValueOnce({ ...progress, files: {}, next: "cursor2" })
    .mockResolvedValueOnce({ ...progress, viewer: "another account" })
    .mockResolvedValue(progress);
  api.setViewed.mockRejectedValueOnce("The reviewed head changed.");
  await openFiles();
  await screen.findByText(/The pull request changed/);
  expect(binaries()).toHaveLength(2);
  expect(screen.queryByRole("checkbox")).toBeNull();
  fireEvent.click(button("Refresh review progress"));
  await screen.findByText("1/2 viewed");
  fireEvent.click(checkbox("Mark src/two.png as viewed"));
  await screen.findByText("The reviewed head changed.");
  expect(binaries()).toHaveLength(1);
  expect(checkbox("Mark src/two.png as viewed").getAttribute("aria-checked")).toBe("false");
  fireEvent.click(button("Refresh review progress"));
  await waitFor(() => expect(screen.queryByText("The reviewed head changed.")).toBeNull());
  await screen.findByText("1/2 viewed");
  expect(api.setViewed).toHaveBeenCalledTimes(1);
});

it("filters the changed-file tree and reveals a collapsed patch without changing remote state", async () => {
  api.viewedPage.mockResolvedValue(progress);
  await openFiles();
  await screen.findByText("1/2 viewed");
  fireEvent.click(button("Browse changed files"));
  const tree = within(screen.getByRole("navigation", { name: "Changed files" }));
  fireEvent.click(tree.getByRole("button", { name: "Hide viewed files" }));
  expect(tree.queryByRole("button", { name: "src/one.png, viewed" })).toBeNull();
  fireEvent.click(tree.getByRole("button", { name: "Show viewed files" }));
  fireEvent.click(tree.getByRole("button", { name: "Show as list" }));
  const filter = tree.getByLabelText("Filter changed files");
  fireEvent.change(filter, { target: { value: "ONE." } });
  expect(tree.queryByRole("button", { name: "src/two.png" })).toBeNull();
  fireEvent.keyDown(filter, { key: "Enter" });
  expect(binaries()).toHaveLength(2);
  expect(api.setViewed).not.toHaveBeenCalled();
});

it("does not request GitHub metadata for other forges", async () => {
  api.pullRequests.mockResolvedValue([
    { ...request(4), url: "https://gitlab.com/example/repo/-/merge_requests/4" },
  ]);
  api.pullRequestDiff.mockResolvedValue(changedFiles);
  render(view);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  await screen.findAllByText("Binary file changed");
  expect(api.viewedPage).not.toHaveBeenCalled();
});

async function openTextChange() {
  api.pullRequests.mockResolvedValue([githubRequest(1), githubRequest(2)]);
  api.viewedPage.mockResolvedValue({ ...progress, files: { "src/test.ts": false } });
  api.pullRequestDiff.mockResolvedValue({
    files: [
      {
        path: "src/test.ts",
        added: 2,
        removed: 1,
        patch: [
          "diff --git a/src/test.ts b/src/test.ts",
          "--- a/src/test.ts",
          "+++ b/src/test.ts",
          "@@ -12,2 +17,3 @@",
          "-const x = 1;",
          "+const x = 2;",
          "+const y = 3;",
          " run();",
          "",
        ].join("\n"),
      },
    ],
  });
  render(view);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  await screen.findByText("0/1 viewed");
}

it("posts a line range only after explicit review, retaining the text after provider rejection", async () => {
  api.lineComment.mockRejectedValueOnce("Please sign in again.").mockResolvedValue("84");
  await openTextChange();
  fireEvent.click(button("Comment on lines in src/test.ts"));
  const editor = within(await screen.findByRole("dialog"));
  expect(editor.getByText("Comment on example/fixture #1")).toBeTruthy();
  expect((editor.getByLabelText("Line") as HTMLInputElement).value).toBe("17");
  const body = editor.getByPlaceholderText("Leave a review comment") as HTMLTextAreaElement;
  fireEvent.change(body, { target: { value: "Keep the two expressions together." } });
  const through = editor.getByLabelText("Through line (optional)");
  fireEvent.change(through, { target: { value: "21" } });
  const post = editor.getByRole("button", { name: "Post to GitHub" });
  expect(post.hasAttribute("disabled")).toBe(true);
  expect(api.lineComment).not.toHaveBeenCalled();
  fireEvent.change(through, { target: { value: "18" } });
  fireEvent.click(post);
  await editor.findByText("Please sign in again.");
  expect(body.value).toBe("Keep the two expressions together.");
  expect(api.lineComment).toHaveBeenCalledExactlyOnceWith(
    "/temp/fixture",
    {
      number: 1,
      headSha: githubRequest(1).headSha,
      url: githubRequest(1).url,
      cursor: null,
    },
    {
      viewer: progress.viewer,
      baseSha: progress.baseSha,
      path: "src/test.ts",
      startLine: 17,
      line: 18,
      left: false,
      body: body.value,
    },
  );
  fireEvent.click(post);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.lineComment).toHaveBeenCalledTimes(2);
  expect(api.commentPullRequest).not.toHaveBeenCalled();
  expect(api.setViewed).not.toHaveBeenCalled();
});

it("uses deleted-side coordinates only after choosing Original and lets a person cancel privately", async () => {
  await openTextChange();
  fireEvent.click(button("Comment on lines in src/test.ts"));
  const editor = within(await screen.findByRole("dialog"));
  fireEvent.click(editor.getByRole("radio", { name: "Original" }));
  expect((editor.getByLabelText("Line") as HTMLInputElement).value).toBe("12");
  fireEvent.change(editor.getByPlaceholderText("Leave a review comment"), {
    target: { value: "Not for posting." },
  });
  fireEvent.click(editor.getByRole("button", { name: "Cancel" }));
  expect(api.lineComment).not.toHaveBeenCalled();
});

it("opens the exact review picked in the inbox and rejects a different repository's duplicate", async () => {
  const url = "https://github.com/example/fixture/pull/2";
  const open = () =>
    render(
      <ProjectPullRequestsView
        checkout="/temp/fixture"
        repoLabel="fixture"
        defaultBranch="main"
        webUrl="https://github.com/example/fixture"
        initialItem={{ number: 2, url, projectId: "p", filter: "open" }}
      />,
    );
  api.pullRequests.mockResolvedValueOnce([request(1), { ...request(2), url }]);
  const first = open();
  await screen.findByRole("button", { name: "Merge #2" });
  expect(screen.queryByRole("button", { name: "Merge #1" })).toBeNull();
  first.unmount();
  api.pullRequests.mockResolvedValueOnce([
    request(1),
    { ...request(2), url: url.replace("example", "other") },
  ]);
  open();
  await screen.findByText(/no longer in the project list/);
  expect(screen.queryByRole("button", { name: /Merge #/ })).toBeNull();
});

it("opens a paged selection on the exact repository and number", async () => {
  const remote = "https://github.com/example/fixture";
  const target = {
    projectId: "project",
    url: remote + "/pull/70",
    number: 70,
    filter: "open" as const,
    tracker: { account: "person", remote },
  };
  api.trackerPullRequest.mockResolvedValue({ ...request(70), url: target.url });
  render(<ProjectPullRequestsView {...view.props} initialItem={target} />);
  await screen.findByRole("button", { name: "Merge #70" });
  expect(api.trackerPullRequest).toHaveBeenCalledExactlyOnceWith(
    "person",
    "/temp/fixture",
    remote,
    "open",
    target,
  );
  expect(api.mergePullRequest).not.toHaveBeenCalled();
});
