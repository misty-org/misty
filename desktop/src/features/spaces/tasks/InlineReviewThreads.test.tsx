import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { buildInlineReviewComments, matchingThread } from "@misty/work/git/inline_threads";

const api = vi.hoisted(() => ({
  session: 1,
  pullRequests: vi.fn(),
  pullRequestDiff: vi.fn(),
  viewedPage: vi.fn(),
  reviewThreads: vi.fn(),
  reviewThreadAction: vi.fn(),
  commentPullRequest: vi.fn(),
  lineComment: vi.fn(),
}));
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPISessionGeneration: () => api.session,
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
// Exercise the actual controls, parser and grouped line annotations without
// a layout engine. Only the virtualized viewport is replaced for jsdom.
vi.mock("@pierre/diffs/react", () => ({
  FileDiff: ({
    lineAnnotations,
    renderAnnotation,
  }: {
    lineAnnotations: unknown[];
    renderAnnotation: (row: unknown) => ReactNode;
  }) => <>{lineAnnotations.map(renderAnnotation)}</>,
}));

const checkout = "/fixture/approved";
const request = {
  number: 71,
  title: "Feature",
  state: "OPEN",
  author: "octo",
  headRef: "feature",
  baseRef: "main",
  url: "https://github.com/fixture/repo/pull/71",
  headSha: "cd".repeat(20),
  isDraft: false,
};
const reviewTarget = { number: request.number, headSha: request.headSha, url: request.url };
const thread = {
  id: "thread-1",
  path: "doc.md",
  line: 1,
  left: false,
  resolved: false,
  comments: [
    { id: "45", author: "Alex", body: "Good change" },
    { id: "49", author: "Sam", body: "Also checked" },
  ],
};
const progress = {
  viewer: "viewer-1",
  baseSha: "ba".repeat(20),
  files: { "doc.md": false },
  next: null,
};
const page = { threads: [thread], next: null };
const template = (
  <ProjectPullRequestsView
    checkout={checkout}
    repoLabel="repo"
    defaultBranch="main"
    webUrl="https://github.com/fixture/repo"
  />
);
const role = (name: string | RegExp) => screen.findByRole("button", { name });
const openThread = /Open thread by Alex at doc.md:1/;
async function press(button: HTMLElement) {
  await act(async () => {
    fireEvent.click(button);
  });
}
const click = async (name: string | RegExp) => press(await role(name));
const modal = () => screen.findByRole("dialog", { name: "Review thread in #71" });
const composer = () =>
  screen.findByRole("textbox", { name: "Reply to doc.md:1" }) as Promise<HTMLTextAreaElement>;
beforeEach(() => {
  vi.resetAllMocks();
  api.session = 1;
  api.pullRequests.mockResolvedValue([request]);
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
  api.viewedPage.mockResolvedValue(progress);
  api.reviewThreads.mockResolvedValue(page);
  api.reviewThreadAction.mockResolvedValue(undefined);
});
afterEach(cleanup);

async function loadInline() {
  render(template);
  await press(await screen.findByRole("radio", { name: "Files" }));
  await screen.findByText("0/1 viewed");
  expect(api.reviewThreads).not.toHaveBeenCalled();
  await click("Load inline review comments");
  await role(openThread);
}

it("keeps a single root action, posts only on explicit request to the correct thread page and updates the inline body", async () => {
  api.reviewThreads.mockResolvedValueOnce({ threads: [], next: "review-page-2" });
  await loadInline();
  expect(screen.getAllByRole("button", { name: /Open thread by/ })).toHaveLength(1);
  await click(openThread);
  await modal();
  await click("Reply");
  fireEvent.change(await composer(), { target: { value: "  Draft response  " } });
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
  const updated = {
    ...thread,
    comments: [...thread.comments, { id: "52", author: "Mira", body: "Draft response" }],
  };
  api.reviewThreads
    .mockResolvedValueOnce(page)
    .mockResolvedValueOnce({ threads: [updated], next: null });
  await click("Post reply");
  await waitFor(() =>
    expect(api.reviewThreadAction).toHaveBeenCalledExactlyOnceWith(
      checkout,
      { ...reviewTarget, cursor: "review-page-2" },
      "thread-1",
      { kind: "reply", body: "Draft response" },
    ),
  );
  await waitFor(() =>
    expect(screen.queryByRole("textbox", { name: "Reply to doc.md:1" })).toBeNull(),
  );
  expect(api.viewedPage).toHaveBeenLastCalledWith(checkout, { ...reviewTarget, cursor: null });
  expect(api.reviewThreads).toHaveBeenLastCalledWith(checkout, {
    ...reviewTarget,
    cursor: "review-page-2",
  });
  await press(within(await modal()).getByRole("button", { name: "Close" }));
  await screen.findByText("Draft response");
  expect(api.lineComment).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
});

it("keeps inline drafts with the same PR in Overview and returns to Files without posting", async () => {
  await loadInline();
  await click(openThread);
  await click("Reply");
  fireEvent.change(await composer(), { target: { value: "From the diff" } });
  await press(within(await modal()).getByRole("button", { name: "Close" }));
  await press(await screen.findByRole("radio", { name: "Overview" }));
  await click(/Review threads/);
  expect((await composer()).value).toBe("From the diff");
  fireEvent.change(await composer(), { target: { value: "From overview" } });
  await press(await screen.findByRole("radio", { name: "Files" }));
  await click("Load inline review comments");
  await click(openThread);
  expect((await composer()).value).toBe("From overview");
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
});

it("resolves and reopens a thread in place, without sending any comment", async () => {
  await loadInline();
  await click(openThread);
  await click("Resolve thread");
  await role("Reopen thread");
  expect(api.reviewThreadAction.mock.lastCall?.[3]).toEqual({ kind: "resolve" });
  api.reviewThreads.mockResolvedValue({ threads: [{ ...thread, resolved: true }], next: null });
  await click("Reopen thread");
  await role("Resolve thread");
  expect(api.reviewThreadAction.mock.lastCall?.[3]).toEqual({ kind: "reopen" });
  expect(api.commentPullRequest).not.toHaveBeenCalled();
});

it("drops the action if the session changes during the verification read", async () => {
  await loadInline();
  await click(openThread);
  await click("Reply");
  fireEvent.change(await composer(), { target: { value: "Private to this user" } });
  api.viewedPage.mockImplementationOnce(async () => {
    api.session++;
    return progress;
  });
  await click("Post reply");
  expect(api.reviewThreadAction).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
});

it.each(["viewer", "base", "head", "moved", "outdated", "root", "duplicate"])(
  "blocks a changed %s and retains the unposted text",
  async (change) => {
    await loadInline();
    await click(openThread);
    await click("Reply");
    fireEvent.change(await composer(), { target: { value: "Keep me" } });
    if (change === "viewer") api.viewedPage.mockResolvedValue({ ...progress, viewer: "another" });
    else if (change === "base")
      api.viewedPage.mockResolvedValue({ ...progress, baseSha: "dc".repeat(20) });
    else if (change === "head") api.reviewThreads.mockRejectedValue(new Error("Head changed."));
    else if (change === "duplicate")
      api.reviewThreads.mockResolvedValue({ threads: [thread, thread], next: null });
    else {
      const changed = {
        ...thread,
        ...(change === "moved"
          ? { line: 3 }
          : change === "outdated"
            ? { outdated: true }
            : { comments: [thread.comments[1]] }),
      };
      api.reviewThreads.mockResolvedValue({ threads: [changed], next: null });
    }
    await click("Post reply");
    await within(await modal()).findByRole("alert");
    expect(api.reviewThreadAction).not.toHaveBeenCalled();
    expect((await composer()).value).toBe("Keep me");
    expect(api.commentPullRequest).not.toHaveBeenCalled();
  },
);
it("refuses outdated or invalid coordinates and never treats a generated id as a reply target", () => {
  for (const item of [
    { ...thread, outdated: true },
    { ...thread, line: 0 },
    { ...thread, start: 2 },
  ])
    expect(buildInlineReviewComments(item, null)).toEqual([]);
  const guest = buildInlineReviewComments(
    { ...thread, comments: [{ id: null, author: "Removed", body: "old" }] },
    null,
  )[0]!;
  expect(guest.threadCursor).toBeUndefined();
  const left = buildInlineReviewComments({ ...thread, left: true }, "cursor")[0]!;
  expect(left.left).toBe(true);
  expect(() => matchingThread([thread], left)).toThrow();
});
