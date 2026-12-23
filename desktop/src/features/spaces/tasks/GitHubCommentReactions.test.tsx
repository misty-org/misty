import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";

const api = vi.hoisted(() => ({
  account: "owner",
  space: "group",
  pullRequests: vi.fn(),
  reviewThreads: vi.fn(),
  reviewReaction: vi.fn(),
  editReviewComment: vi.fn(),
  reviewThreadAction: vi.fn(),
  commentPullRequest: vi.fn(),
  pullRequestDiff: vi.fn(),
  viewedPage: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/app-windows", async (load) => ({
  ...(await load<object>()),
  currentProfile: () => ({ id: "desktop" }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: () => () => {},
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

const remote = "https://github.com/group/project";
const props = {
  checkout: "/approved/root",
  spaceId: "group",
  repoLabel: "group/project",
  webUrl: remote,
  defaultBranch: "main",
};
const request = { url: remote + "/pull/21", number: 21, headSha: "cd".repeat(20) };
const target = { ...request, account: "owner", folder: props.checkout, remote };
const pr = {
  ...request,
  title: "Change",
  headRef: "fix",
  baseRef: "main",
  author: "person",
  isDraft: false,
  state: "open",
  checks: [],
};
const meta = {
  viewer: "owner-login",
  revision: "a".repeat(64),
  items: [{ content: "rocket", count: 2, viewerHasReacted: true }],
};
const comment = { id: "17", author: "alex", body: "Second", reactions: meta };
const row = {
  id: "thread-a",
  path: "doc.md",
  line: 1,
  left: false,
  resolved: false,
  comments: [{ id: "10", author: "sam", body: "First" }, comment],
};
const page = { threads: [row], next: null };
const click = async (name: string | RegExp) => {
  const btn = await screen.findByRole("button", { name });
  await act(async () => {
    fireEvent.click(btn);
  });
};
beforeEach(() => {
  vi.resetAllMocks();
  api.account = "owner";
  api.space = "group";
  api.pullRequests.mockResolvedValue([pr]);
  api.reviewThreads.mockResolvedValue(page);
  api.pullRequestDiff.mockResolvedValue({
    files: [
      {
        path: "doc.md",
        added: 1,
        removed: 1,
        patch:
          "diff --git a/doc.md b/doc.md\n--- a/doc.md\n+++ b/doc.md\n@@ -1 +1 @@\n-before\n+after\n",
      },
    ],
  });
  api.viewedPage.mockResolvedValue({
    viewer: "owner-login",
    baseSha: "dd".repeat(20),
    files: { "doc.md": false },
    next: null,
  });
});
afterEach(() => {
  cleanup();
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
});

it("confirms the exact actor, reaction, reply and reviewed page and refreshes counts", async () => {
  api.reviewThreads.mockResolvedValueOnce({ threads: [], next: "thread-page-2" });
  render(<ProjectPullRequestsView {...props} />);
  await click(/Review threads/);
  await click("Load more threads");
  await click("Reply");
  const draft = (await screen.findByRole("textbox", {
    name: "Reply to doc.md:1",
  })) as HTMLTextAreaElement;
  fireEvent.change(draft, { target: { value: "Still drafting" } });
  await click("React to alex’s GitHub comment");
  await click("Add thumbs up reaction");
  await screen.findByText(/as @owner-login/);
  expect(api.reviewReaction).not.toHaveBeenCalled();
  api.reviewThreads.mockResolvedValueOnce({
    threads: [
      {
        ...row,
        comments: [
          row.comments[0],
          {
            ...comment,
            reactions: {
              ...meta,
              items: [...meta.items, { content: "+1", count: 4, viewerHasReacted: true }],
            },
          },
        ],
      },
    ],
    next: null,
  });
  await click("Add on GitHub");
  expect(api.reviewReaction).toHaveBeenCalledExactlyOnceWith(target, "thread-page-2", row.id, {
    commentId: "17",
    revision: meta.revision,
    content: "+1",
    reacted: true,
  });
  expect(api.reviewThreads).toHaveBeenLastCalledWith(props.checkout, {
    ...request,
    cursor: "thread-page-2",
  });
  const latest = await screen.findByRole("button", {
    name: "thumbs up reactions on alex’s comment, 4",
  });
  expect(latest.getAttribute("aria-pressed")).toBe("true");
  expect(draft.value).toBe("Still drafting");
});

it("can cancel removal and does not invent local success after a provider failure", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await click(/Review threads/);
  const current = "rocket reactions on alex’s comment, 2";
  await click(current);
  await click("Cancel");
  expect(api.reviewReaction).not.toHaveBeenCalled();
  api.reviewReaction.mockRejectedValue(Error("Refresh the thread."));
  await click(current);
  await click("Remove on GitHub");
  await screen.findByText("Refresh the thread.");
  expect(api.reviewReaction).toHaveBeenCalledExactlyOnceWith(target, null, row.id, {
    commentId: "17",
    content: "rocket",
    reacted: false,
    revision: meta.revision,
  });
  expect(screen.getByRole("button", { name: current }).getAttribute("aria-pressed")).toBe("true");
});

it("rechecks the latest inline subject and refuses to react to an edited reply", async () => {
  render(<ProjectPullRequestsView {...props} />);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  await click("Load inline review comments");
  await click(/Open thread by sam/);
  await click("React to alex’s GitHub comment");
  await click("Add heart reaction");
  api.reviewThreads.mockResolvedValueOnce({
    threads: [
      {
        ...row,
        comments: [row.comments[0], { ...comment, reactions: { ...meta, revision: "changed" } }],
      },
    ],
    next: null,
  });
  await click("Add on GitHub");
  await screen.findByText(/comment or reaction changed/);
  expect(api.reviewReaction).not.toHaveBeenCalled();
});

it("offers read-only counts for an unbound account", async () => {
  api.account = "";
  render(<ProjectPullRequestsView {...props} />);
  await click(/Review threads/);
  await screen.findByText("🚀 2");
  await waitFor(() => expect(screen.queryByRole("button", { name: /React to alex/ })).toBeNull());
});

it("only saves a reviewed edit on my GitHub note and refetches the original thread", async () => {
  api.reviewThreads.mockResolvedValueOnce({
    threads: [
      {
        ...row,
        comments: [{ ...comment, author: meta.viewer, reactions: { ...meta, canUpdate: true } }],
      },
    ],
    next: null,
  });
  render(<ProjectPullRequestsView {...props} />);
  await click(/Review threads/);
  await click("Edit comment");
  expect(screen.queryByRole("button", { name: "Delete comment" })).toBeNull();
  const field = await screen.findByLabelText("Comment body");
  expect((field as HTMLTextAreaElement).value).toBe("Second");
  fireEvent.change(field, { target: { value: "Updated note" } });
  expect(api.editReviewComment).not.toHaveBeenCalled();
  await click("Save on GitHub");
  expect(api.editReviewComment).toHaveBeenCalledExactlyOnceWith(target, null, row.id, {
    commentId: "17",
    revision: meta.revision,
    body: "Updated note",
  });
  await waitFor(() => expect(api.reviewThreads).toHaveBeenCalledTimes(2));
});
