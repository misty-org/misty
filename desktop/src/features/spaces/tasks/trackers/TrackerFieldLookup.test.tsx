import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { ProjectPullRequestsView } from "@/features/spaces/code-review/ProjectPullRequestsView";
import { ProjectIssuesView } from "@/features/spaces/code-review/ProjectIssuesView";
import { trackerFieldLookup } from "./trackerFieldLookup";
import type { ItemFieldPage } from "@misty-ui/desktop";

const api = vi.hoisted(() => ({
  profile: "desktop",
  space: "work",
  account: "me",
  generation: 1,
  issues: vi.fn(),
  pullRequests: vi.fn(),
  reviewThreads: vi.fn(),
  trackerDetails: vi.fn(),
  updateTrackerDetails: vi.fn(),
  setIssueState: vi.fn(),
  trackerFields: vi.fn(),
  changeTrackerField: vi.fn(),
  commentIssue: vi.fn(),
  changeReviewer: vi.fn(),
  open: vi.fn(),
  invalidate: vi.fn(),
}));
vi.mock("@/features/agents/projectRepository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: () => null,
  useAgentAccountId: () => api.account,
  draftRequestForLocalAgent: api.open,
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: api.profile }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: (fn: () => void) => {
    api.invalidate.mockImplementation(fn);
    return () => api.invalidate.mockReset();
  },
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));
const webUrl = "https://github.com/acme/app";
const props = {
  checkout: "/approved/repo",
  spaceId: "work",
  repoLabel: "app",
  webUrl,
  defaultBranch: "trunk",
};
const issue = {
  title: "Update guide",
  number: 7,
  url: webUrl + "/issues/7",
  author: "dev",
  state: "OPEN",
  body: "Text",
  labels: ["help"],
  assignees: ["user1"],
  comments: [],
};
const pr = {
  ...issue,
  headSha: "a".repeat(40),
  headRef: "docs",
  baseRef: "trunk",
  isDraft: false,
  url: webUrl + "/pull/7",
  checks: [],
};
const target = {
  account: "me",
  folder: props.checkout,
  remote: webUrl,
  number: 7,
  url: issue.url,
  headSha: null,
};
const viewer = { id: 11, name: "local" };
const details = {
  number: 7,
  title: "Update guide",
  body: "Text",
  revision: "d".repeat(64),
  state: "open",
  viewer,
};
const existing = { id: 2, name: "help" };
const label = { id: 5, name: "api/ui, release #2" };
const revision = "2026-01-01T12:34:56Z";
const page = {
  viewer,
  revision,
  selected: [existing],
  candidates: [existing, label],
  hasMore: false,
};
const press = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
// The dialog's corner button is also named Close, so press the one whose text says it.
const pressClose = async () => fireEvent.click(await screen.findByText("Close"));
const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.resetAllMocks();
  Object.assign(api, { account: "me", profile: "desktop", space: "work", generation: 1 });
  api.issues.mockResolvedValue([issue]);
  api.trackerDetails.mockResolvedValue(details);
  api.updateTrackerDetails.mockResolvedValue(undefined);
  api.pullRequests.mockResolvedValue([pr]);
  api.reviewThreads.mockResolvedValue({ threads: [], next: null });
  api.trackerFields.mockResolvedValue(page);
  api.changeTrackerField.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  expect(api.commentIssue).not.toHaveBeenCalled();
  expect(api.setIssueState).not.toHaveBeenCalled();
  expect(api.changeReviewer).not.toHaveBeenCalled();
  expect(api.open).not.toHaveBeenCalled();
});

it("loads only on request, confirms one exact GitHub label delta and retains the issue comment draft", async () => {
  render(<ProjectIssuesView {...props} />);
  const draft = await screen.findByPlaceholderText("Leave a comment");
  fireEvent.change(draft, { target: { value: "unsent comment" } });
  expect(api.trackerFields).not.toHaveBeenCalled();
  await press("Edit labels");
  const find = await screen.findByRole("combobox");
  expect(api.trackerFields).toHaveBeenCalledExactlyOnceWith(target, "labels", 1);
  expect(screen.getAllByRole("option")).toHaveLength(2);
  fireEvent.change(find, { target: { value: "release" } });
  fireEvent.keyDown(find, { key: "ArrowDown" });
  fireEvent.keyDown(find, { key: "Enter" });
  await screen.findByText(/using @local on GitHub/);
  expect(api.changeTrackerField).not.toHaveBeenCalled();
  await press("Back");
  expect(api.changeTrackerField).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByText("Add " + label.name));
  await press("Add");
  await waitFor(() => expect(api.issues).toHaveBeenCalledTimes(2));
  expect(api.changeTrackerField).toHaveBeenCalledExactlyOnceWith(target, {
    revision,
    viewer,
    action: "add",
    page: 1,
    expected: [existing],
    field: "labels",
    value: label,
  });
  expect((screen.getByPlaceholderText("Leave a comment") as HTMLTextAreaElement).value).toBe(
    "unsent comment",
  );
});

it("keeps the chosen page, PR head and reviewer lists separate from assignees", async () => {
  const assignee = { id: 4, name: "dev" };
  const extra = { id: 6, name: "alex" };
  const first = { ...page, selected: [assignee], candidates: [assignee] };
  api.trackerFields
    .mockResolvedValueOnce({ ...first, hasMore: true })
    .mockResolvedValueOnce({ ...first, candidates: [extra] });
  render(<ProjectPullRequestsView {...props} />);
  await press("Edit assignees");
  await press("Load more");
  fireEvent.click(await screen.findByText("Assign @alex"));
  expect(api.changeTrackerField).not.toHaveBeenCalled();
  await press("Assign");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(api.changeTrackerField).toHaveBeenCalledExactlyOnceWith(
    { ...target, url: pr.url, headSha: pr.headSha },
    {
      revision,
      viewer,
      action: "add",
      page: 2,
      expected: [assignee],
      field: "assignees",
      value: extra,
    },
  );
});

it("reloads after a lost acknowledgement and does not replay the removal", async () => {
  const pending = deferred<void>();
  api.changeTrackerField.mockReturnValue(pending.promise);
  render(<ProjectIssuesView {...props} />);
  await press("Edit labels");
  fireEvent.click(await screen.findByText("Remove help"));
  await press("Remove");
  await press("Remove");
  expect(api.changeTrackerField).toHaveBeenCalledExactlyOnceWith(target, {
    revision,
    viewer,
    action: "remove",
    page: 1,
    expected: [existing],
    field: "labels",
    value: existing,
  });
  await act(async () => pending.reject(Error("lost reply")));
  await waitFor(() => expect(api.issues).toHaveBeenCalledTimes(2));
  expect(api.changeTrackerField).toHaveBeenCalledTimes(1);
});

it("drops stale results and mismatched pages, including after account or Space changes", async () => {
  api.trackerFields
    .mockResolvedValueOnce({ ...page, hasMore: true })
    .mockResolvedValueOnce({ ...page, revision: "stale" });
  render(<ProjectIssuesView {...props} />);
  await press("Edit labels");
  await press("Load more");
  await screen.findByText(/Couldn’t load current labels/);
  expect(screen.queryAllByRole("option")).toHaveLength(0);
  const slow = deferred<ItemFieldPage>();
  api.trackerFields.mockReturnValue(slow.promise);
  await press("Refresh");
  act(() => {
    api.generation++;
    api.invalidate();
  });
  await act(async () => slow.resolve(page));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.changeTrackerField).not.toHaveBeenCalled();
});

it("fails closed on wrong team, provider, kind, state, head, identity and malformed candidates", async () => {
  const lookup = (selected = issue) =>
    trackerFieldLookup("issue", selected, props.checkout, webUrl, "work", false);
  for (const invalid of [
    { ...issue, state: "MERGED" },
    { ...issue, url: pr.url },
    { ...issue, url: "https://github.com/other/app/issues/7" },
  ])
    expect(lookup(invalid)).toBeUndefined();
  expect(
    trackerFieldLookup("pr", { ...pr, headSha: "short" }, props.checkout, webUrl, "work", false),
  ).toBeUndefined();
  expect(
    trackerFieldLookup(
      "issue",
      issue,
      props.checkout,
      "https://gitlab.com/acme/app",
      "work",
      false,
    ),
  ).toBeUndefined();
  const closed = lookup({ ...issue, state: "CLOSED" })!;
  await expect(closed.read("labels", 1)).rejects.toThrow();
  const source = lookup()!;
  api.trackerFields.mockResolvedValueOnce({ ...page, candidates: [{ id: 2, name: "\u202efake" }] });
  await expect(source.read("labels", 1)).rejects.toThrow();
  await expect(source.read("labels", 101)).rejects.toThrow();
  api.space = "another";
  expect(lookup()).toBeUndefined();
  await expect(
    source.change({
      field: "labels",
      viewer,
      revision,
      page: 1,
      value: existing,
      action: "remove",
      expected: [existing],
    }),
  ).rejects.toThrow();
  expect(api.changeTrackerField).not.toHaveBeenCalled();
});

it("reviews only changed text and requires explicit confirmation on the pinned pull request", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await press("Edit pull request");
  const body = await screen.findByLabelText("Description");
  fireEvent.change(body, { target: { value: "@no file\nNew detail  " } });
  await press("Review");
  expect(screen.getByText("Current description")).toBeTruthy();
  expect(screen.getByText("New description")).toBeTruthy();
  expect(screen.queryByText("New title")).toBeNull();
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  await press("Back");
  await press("Cancel");
  await press("Keep editing");
  await press("Review");
  await press("Save");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(
    { ...target, headSha: pr.headSha, url: pr.url },
    {
      viewer,
      revision: details.revision,
      operation: { action: "edit", body: "@no file\nNew detail  " },
    },
  );
});

it("keeps issue drafts after a lost response and refreshes untouched fields before reconfirmation", async () => {
  api.updateTrackerDetails.mockRejectedValueOnce(Error("stale"));
  render(<ProjectIssuesView {...props} />);
  await press("Edit issue");
  const title = await screen.findByLabelText("Title");
  fireEvent.change(title, { target: { value: "New story" } });
  await press("Review");
  await press("Save");
  await screen.findByText(/Couldn’t confirm this change/);
  const newer = { ...details, body: "Their updated note", revision: "e".repeat(64) };
  api.trackerDetails.mockResolvedValue(newer);
  await press("Refresh");
  await waitFor(() =>
    expect((screen.getByLabelText("Description") as HTMLTextAreaElement).value).toBe(newer.body),
  );
  expect((screen.getByLabelText("Title") as HTMLInputElement).value).toBe("New story");
  expect(api.updateTrackerDetails).toHaveBeenCalledTimes(1);
  await press("Review");
  await press("Save");
  await waitFor(() => expect(api.issues).toHaveBeenCalledTimes(2));
  expect(api.updateTrackerDetails).toHaveBeenLastCalledWith(target, {
    viewer,
    revision: newer.revision,
    operation: { action: "edit", title: "New story" },
  });
});

async function openStatus(closed = false) {
  render(<ProjectIssuesView {...props} />);
  const state = await screen.findByRole("button", {
    name: "Issue status, " + (closed ? "Closed" : "Open"),
  });
  fireEvent.keyDown(state, { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: closed ? "Open" : "Closed" }));
}
it("checks the duplicate issue number, actor and exact destination before closing", async () => {
  await openStatus();
  fireEvent.click(await screen.findByRole("radio", { name: "Duplicate" }));
  const input = screen.getByLabelText("Original issue number");
  for (const number of ["#7", "0", "12abc", "https://github.com/other/app/issues/8"]) {
    fireEvent.change(input, { target: { value: number } });
    await press("Review");
    expect(api.trackerDetails).toHaveBeenCalledTimes(1);
  }
  fireEvent.change(input, { target: { value: "#8" } });
  const other = { ...details, title: "Original ticket", number: 8, revision: "c".repeat(64) };
  api.trackerDetails.mockResolvedValueOnce(other);
  await press("Review");
  await screen.findByText(/duplicate of #8.*Original ticket/);
  expect(api.trackerDetails).toHaveBeenLastCalledWith(target, 8);
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  await pressClose();
  expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(target, {
    viewer,
    revision: details.revision,
    operation: { action: "duplicate", number: 8, revision: other.revision },
  });
});
it.each([
  ["Completed", "completed"],
  ["Not planned", "not_planned"],
])("reviews the %s reason before closing", async (label, reason) => {
  await openStatus();
  fireEvent.click(await screen.findByRole("radio", { name: label }));
  await press("Review");
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  await pressClose();
  expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(target, {
    viewer,
    revision: details.revision,
    operation: { action: "close", reason },
  });
});
it("reopens only a freshly verified closed issue", async () => {
  api.issues.mockResolvedValue([{ ...issue, state: "CLOSED" }]);
  api.trackerDetails.mockResolvedValue({ ...details, state: "closed" });
  await openStatus(true);
  await screen.findByText(/Move this issue back/);
  await press("Review");
  await press("Reopen");
  expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(target, {
    viewer,
    revision: details.revision,
    operation: { action: "reopen" },
  });
});

it("does not fall back to the number-only command if the GitHub checkout no longer matches", async () => {
  api.issues.mockResolvedValue([{ ...issue, url: "https://github.com/other/app/issues/7" }]);
  await openStatus();
  expect(api.trackerDetails).not.toHaveBeenCalled();
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  expect(api.setIssueState).not.toHaveBeenCalled();
});
