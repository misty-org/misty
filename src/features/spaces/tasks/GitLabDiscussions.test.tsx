import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { deferred } from "@/tests/deferred";

const api = vi.hoisted(() => ({
  account: "me",
  space: "work",
  pullRequests: vi.fn(),
  pullRequestDiff: vi.fn(),
  gitlabReviewFiles: vi.fn(),
  gitlabLineComment: vi.fn(),
  gitlabDiscussions: vi.fn(),
  gitlabDiscussionAction: vi.fn(),
  reviewThreads: vi.fn(),
  reviewThreadAction: vi.fn(),
  commentPullRequest: vi.fn(),
  invalidate: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/app-windows", async (load) => ({
  ...(await load<object>()),
  currentProfile: () => ({ id: "desktop" }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: (fn: () => void) => {
    api.invalidate.mockImplementation(fn);
    return () => api.invalidate.mockReset();
  },
}));
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => 2,
  isAPISessionTransitioning: () => false,
}));

vi.mock("@pierre/diffs/react", () => ({
  FileDiff: ({
    lineAnnotations,
    renderAnnotation,
  }: {
    lineAnnotations: unknown[];
    renderAnnotation: (row: unknown) => ReactNode;
  }) => <>{lineAnnotations.map(renderAnnotation)}</>,
}));
const remote = "https://gitlab.com/team/tools/repo";
const props = {
  checkout: "/approved/repo",
  spaceId: "work",
  repoLabel: "repo",
  webUrl: remote,
  defaultBranch: "main",
};
const target = {
  account: "me",
  folder: props.checkout,
  remote,
  url: remote + "/-/merge_requests/4",
  number: 4,
  headSha: "a".repeat(40),
};
const pr = {
  title: "Improve docs",
  url: target.url,
  number: 4,
  ciHeadSha: target.headSha,
  headRef: "fix",
  baseRef: "main",
  author: "dev",
  isDraft: false,
  state: "opened",
  checks: [],
};
const note = { id: "25", author: "dev", body: "Check?", url: target.url + "#note_25" };
const row = {
  id: "b".repeat(40),
  path: "guide.md",
  line: 7,
  left: true,
  resolved: false,
  comments: [note],
  revision: "e".repeat(64),
};
const file = {
  path: "guide.md",
  oldPath: "guide.md",
  patch: "@@ -7 +7 @@\n-before\n+after\n",
  revision: "d".repeat(64),
};
const snapshot = { revision: "a".repeat(64), more: false, files: [file] };
const page = { threads: [row], next: null };
const click = async (name: string | RegExp) =>
  fireEvent.click(await screen.findByRole("button", { name }));
const reply = () =>
  screen.findByRole("textbox", { name: "Reply to guide.md:7" }) as Promise<HTMLTextAreaElement>;
const open = async () => {
  render(<ProjectPullRequestsView {...props} />);
  expect(api.gitlabDiscussions).not.toHaveBeenCalled();
  await click(/Review threads/);
};
beforeEach(() => {
  vi.resetAllMocks();
  api.account = "me";
  api.space = "work";
  api.pullRequests.mockResolvedValue([pr]);
  api.pullRequestDiff.mockResolvedValue({
    files: [
      {
        path: "guide.md",
        added: 1,
        removed: 1,
        patch: "diff --git a/guide.md b/guide.md\n--- a/guide.md\n+++ b/guide.md\n" + file.patch,
      },
    ],
  });
  api.gitlabReviewFiles.mockResolvedValue(snapshot);
  api.gitlabLineComment.mockResolvedValue({ id: "44", threadId: "a".repeat(40) });
  api.gitlabDiscussions.mockResolvedValue(page);
});
afterEach(() => {
  cleanup();
  expect(api.reviewThreads).not.toHaveBeenCalled();
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
});

it("loads a nested GitLab MR and explicitly posts to the exact discussion on its original page", async () => {
  api.gitlabDiscussions.mockResolvedValueOnce({ threads: [], next: "2" });
  await open();
  await click("Load more threads");
  await screen.findByRole("button", { name: "Open thread on GitLab for guide.md:7" });
  expect(api.gitlabDiscussions.mock.calls).toEqual([
    [target, 1],
    [target, 2],
  ]);
  await click("Reply");
  fireEvent.change(await reply(), { target: { value: " My reply " } });
  expect(api.gitlabDiscussionAction).not.toHaveBeenCalled();
  await click("Post reply");
  await waitFor(() => expect(api.gitlabDiscussions).toHaveBeenCalledTimes(3));
  expect(api.gitlabDiscussions).toHaveBeenLastCalledWith(target, 2);
  expect(api.gitlabDiscussionAction).toHaveBeenCalledExactlyOnceWith(target, 2, {
    id: row.id,
    revision: row.revision,
    action: { kind: "reply", body: "My reply" },
  });
  await click("Reply");
  expect((await reply()).value).toBe("");
});

it("rechecks provider status after resolve and reopens using the new revision", async () => {
  await open();
  const revision = "f".repeat(64);
  await screen.findByRole("button", { name: "Resolve thread" });
  api.gitlabDiscussions.mockResolvedValueOnce({
    threads: [{ ...row, resolved: true, revision }],
    next: null,
  });
  await click("Resolve thread");
  await click("Reopen thread");
  await screen.findByRole("button", { name: "Resolve thread" });
  expect(api.gitlabDiscussionAction.mock.calls).toEqual([
    [target, 1, { id: row.id, revision: row.revision, action: { kind: "resolve" } }],
    [target, 1, { id: row.id, revision, action: { kind: "reopen" } }],
  ]);
});

it("retains an unconfirmed reply and refuses a cross-account send", async () => {
  api.gitlabDiscussionAction.mockRejectedValue(new Error("Refresh the review."));
  await open();
  await click("Reply");
  fireEvent.change(await reply(), { target: { value: "Read again" } });
  await click("Post reply");
  await screen.findByText("Refresh the review.");
  expect((await reply()).value).toBe("Read again");
  api.account = "other";
  await click("Post reply");
  expect(api.gitlabDiscussionAction).toHaveBeenCalledTimes(1);
});

it("hides an invalidated review before late discussion results arrive", async () => {
  const wait = deferred<typeof page>();
  api.gitlabDiscussions.mockReturnValue(wait.promise);
  await open();
  await waitFor(() => expect(api.gitlabDiscussions).toHaveBeenCalledOnce());
  await act(async () => {
    api.space = "other";
    api.invalidate();
    wait.resolve(page);
    await wait.promise;
  });
  expect(screen.queryByRole("button", { name: "Reply" })).toBeNull();
});

it("rejects cross-MR links and does not guess a reply target", async () => {
  api.gitlabDiscussions.mockResolvedValue({
    threads: [{ ...row, comments: [{ ...note, url: remote + "/-/merge_requests/5#note_25" }] }],
    next: null,
  });
  await open();
  await screen.findByText("Refresh the GitLab review.");
  expect(screen.queryByRole("button", { name: "Reply" })).toBeNull();
  expect(api.gitlabDiscussionAction).not.toHaveBeenCalled();
});

async function files() {
  render(<ProjectPullRequestsView {...props} />);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
}
it("posts only one verified GitLab line from its own diff page and keeps the draft on failure", async () => {
  api.gitlabReviewFiles.mockResolvedValueOnce({ ...snapshot, files: [], more: true });
  api.gitlabLineComment.mockRejectedValueOnce(new Error("Refresh this file first."));
  await files();
  await click("Comment on lines in guide.md");
  expect(api.gitlabReviewFiles.mock.calls).toEqual([
    [target, 1],
    [target, 2],
  ]);
  expect(screen.queryByRole("checkbox", { name: /viewed/ })).toBeNull();
  expect(screen.queryByLabelText("Through line (optional)")).toBeNull();
  expect(screen.queryByText("Post to GitHub")).toBeNull();
  const input = (await screen.findByRole("textbox", { name: "Comment" })) as HTMLTextAreaElement;
  fireEvent.change(input, { target: { value: "Inline note" } });
  expect(api.gitlabLineComment).not.toHaveBeenCalled();
  await click("Post to GitLab");
  await screen.findByText("Refresh this file first.");
  expect(input.value).toBe("Inline note");
  expect(api.gitlabLineComment).toHaveBeenCalledExactlyOnceWith(target, 2, {
    path: "guide.md",
    body: "Inline note",
    left: false,
    line: 7,
    revision: file.revision,
  });
  await click("Post to GitLab");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("requires the provider patch to match the displayed diff, not only its filename", async () => {
  api.gitlabReviewFiles.mockResolvedValueOnce({
    ...snapshot,
    files: [{ ...file, patch: file.patch.replace("before", "earlier") }],
  });
  await files();
  await screen.findByText(/The GitLab diff changed/);
  expect(screen.queryByRole("button", { name: /Comment on lines/ })).toBeNull();
  expect(api.gitlabLineComment).not.toHaveBeenCalled();
});

it("matches old-side discussions and refuses to resolve after a base revision change", async () => {
  await files();
  await click("Load inline review comments");
  await click(/Open thread by dev/);
  await screen.findByRole("dialog", { name: "Review thread in #4" });
  api.gitlabReviewFiles.mockResolvedValueOnce({ ...snapshot, revision: "b".repeat(64) });
  await click("Resolve thread");
  await screen.findByText(/The GitLab diff changed/);
  expect(api.gitlabDiscussionAction).not.toHaveBeenCalled();
});
