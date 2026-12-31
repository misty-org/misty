import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty-ui/desktop";
import { deferred } from "@/tests/deferred";
import { trackerFieldLookup } from "@/features/spaces/tasks/trackers/trackerFieldLookup";
import { useIssueReactions } from "./IssueReactions";

const api = vi.hoisted(() => ({
  space: "work",
  invalidate: vi.fn(),
  issueReactions: vi.fn(),
  reactToIssue: vi.fn(),
  changeIssueComment: vi.fn(),
}));
vi.mock("@/features/agents/projectRepository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: "p" }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: (fn: () => void) => {
    api.invalidate.mockImplementation(fn);
    return () => api.invalidate.mockReset();
  },
}));
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => 1,
  isAPISessionTransitioning: () => false,
}));
const remote = "https://github.com/acme/client";
const issue = {
  number: 7,
  title: "Problem",
  body: "issue",
  author: "sam",
  url: remote + "/issues/7",
  state: "open",
  labels: [],
};
const comment = { id: "C_1", author: "lee", body: "response", createdAt: "2025-12-10" };
const summary = {
  revision: "a".repeat(64),
  viewer: "chris",
  items: [{ content: "heart", count: 1, viewerHasReacted: false }],
};
const data = {
  title: "Problem",
  state: "OPEN",
  rows: [
    { ...issue, id: "I_1", summary },
    { ...comment, summary },
  ],
};
function View({ other = false }: { other?: boolean }) {
  const source = trackerFieldLookup("issue", issue, "/repo", remote, "work", false);
  const renderRow = useIssueReactions(source, issue);
  return (
    <TooltipProvider>
      {renderRow()}
      {renderRow(other ? { ...comment, body: "another" } : comment)}
    </TooltipProvider>
  );
}
afterEach(cleanup);
beforeEach(() => {
  api.space = "work";
  api.issueReactions.mockReset().mockResolvedValue(data);
  api.reactToIssue.mockReset().mockResolvedValue(undefined);
});

it("confirms the comment id independently and reloads after writing", async () => {
  render(<View />);
  fireEvent.click(await screen.findByLabelText("heart reactions on lee’s comment, 1"));
  expect(api.reactToIssue).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByRole("button", { name: "Add on GitHub" }));
  await waitFor(() => expect(api.issueReactions).toHaveBeenCalledTimes(2));
  expect(api.reactToIssue).toHaveBeenCalledWith(
    expect.objectContaining({ account: "me", folder: "/repo", number: 7, url: issue.url }),
    { commentId: "C_1", revision: summary.revision, content: "heart", reacted: true },
  );
});
it("rejects mismatched comment text and clears the issue on a Space change", async () => {
  render(<View other />);
  await screen.findByLabelText("heart reactions on sam’s issue, 1");
  expect(screen.queryByLabelText(/lee’s comment/)).toBeNull();
  act(() => {
    api.space = "new";
    api.invalidate();
  });
  expect(screen.queryByLabelText(/sam’s issue/)).toBeNull();
  expect(api.reactToIssue).not.toHaveBeenCalled();
});
it("drops a late reaction page when the user leaves", async () => {
  const pending = deferred<typeof data>();
  api.issueReactions.mockReturnValueOnce(pending.promise);
  render(<View />);
  act(() => {
    api.space = "new";
    api.invalidate();
  });
  await act(async () => pending.resolve(data));
  expect(screen.queryByRole("button")).toBeNull();
});
it("offers no GitHub reactions for a GitLab issue", () => {
  const web = "https://gitlab.com/acme/client";
  const source = trackerFieldLookup(
    "issue",
    { ...issue, url: web + "/-/issues/7" },
    "/repo",
    web,
    "work",
    false,
  );
  expect(source?.provider).toBe("GitLab");
  expect(source?.reactions).toBeUndefined();
  expect(source?.react).toBeUndefined();
});

it("requires a separate deletion confirmation for my exact comment", async () => {
  api.issueReactions.mockResolvedValueOnce({
    ...data,
    rows: [
      data.rows[0],
      { ...comment, summary: { ...summary, viewer: comment.author }, canDelete: true },
    ],
  });
  render(<View />);
  fireEvent.click(await screen.findByRole("button", { name: "Delete comment" }));
  await screen.findByText("response");
  expect(api.changeIssueComment).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Delete" }));
  await waitFor(() =>
    expect(api.changeIssueComment).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ account: "me", url: issue.url }),
      { kind: "delete", commentId: "C_1", revision: summary.revision },
    ),
  );
});
