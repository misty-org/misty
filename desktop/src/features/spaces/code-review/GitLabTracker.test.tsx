import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { ProjectIssuesView } from "./ProjectIssuesView";
import { trackerFieldLookup } from "@/features/spaces/tasks/trackers/tracker_field_lookup";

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
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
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
const webUrl = "https://gitlab.com/company/team/app";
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
  url: webUrl + "/-/issues/7",
  author: "dev",
  state: "opened",
  body: "Text",
  labels: ["help"],
  assignees: ["user1"],
  comments: [],
};
const pr = {
  ...issue,
  ciHeadSha: "a".repeat(40),
  headRef: "docs",
  baseRef: "trunk",
  isDraft: false,
  url: webUrl + "/-/merge_requests/7",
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
const label = { id: 5, name: "release" };
const revision = "2026-01-01T12:34:56Z";
const page = {
  viewer,
  revision,
  selected: [existing],
  candidates: [existing, label],
  hasMore: false,
};
const press = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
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

it("pins MR metadata edits to the GitLab subgroup, MR IID and CI SHA", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await press("Edit merge request");
  const mr = { ...target, url: pr.url, headSha: pr.ciHeadSha };
  const title = await screen.findByLabelText("Title");
  expect(api.trackerDetails).toHaveBeenCalledExactlyOnceWith(mr, undefined);
  expect(screen.getByText(/team\/app MR !7/)).toBeTruthy();
  fireEvent.change(title, { target: { value: "Draft: Docs" } });
  await press("Review");
  await screen.findByText(/draft status unchanged/);
  fireEvent.change(title, { target: { value: "Docs" } });
  const body = screen.getByLabelText("Description");
  fireEvent.change(body, { target: { value: "text\n/assign @other-user" } });
  await press("Review");
  await screen.findByText(/slash commands/);
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  fireEvent.change(body, { target: { value: "Only documentation" } });
  await press("Review");
  await screen.findByText(/shared item on GitLab/);
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  await press("Save");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(mr, {
    viewer,
    revision: details.revision,
    operation: { action: "edit", title: "Docs", body: "Only documentation" },
  });
});

it("supports MR labels with explicit review and no issue assignee control", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await screen.findByRole("button", { name: "Edit labels" });
  expect(screen.queryByRole("button", { name: "Edit assignees" })).toBeNull();
  await press("Edit labels");
  fireEvent.click(await screen.findByText("Add release"));
  await screen.findByText(/using @local on GitLab/);
  expect(api.changeTrackerField).not.toHaveBeenCalled();
  await press("Add");
  expect(api.changeTrackerField).toHaveBeenCalledExactlyOnceWith(
    { ...target, url: pr.url, headSha: pr.ciHeadSha },
    {
      viewer,
      revision,
      field: "labels",
      page: 1,
      action: "add",
      value: label,
      expected: [existing],
    },
  );
});

it("edits exactly one GitLab issue assignee and refreshes the same issue", async () => {
  const person = { id: 12, name: "member" };
  api.trackerFields.mockResolvedValueOnce({ ...page, candidates: [person] });
  render(<ProjectIssuesView {...props} />);
  await press("Edit assignees");
  fireEvent.click(await screen.findByText("Assign @member"));
  await screen.findByText(/GitLab may notify them/);
  expect(api.changeTrackerField).not.toHaveBeenCalled();
  await press("Assign");
  await waitFor(() => expect(api.issues).toHaveBeenCalledTimes(2));
  expect(api.changeTrackerField).toHaveBeenCalledExactlyOnceWith(target, {
    viewer,
    revision,
    field: "assignees",
    page: 1,
    action: "add",
    value: person,
    expected: [existing],
  });
});

it.each([false, true])(
  "reviews native GitLab issue state without GitHub close reasons, closed=%s",
  async (closed) => {
    if (closed) {
      api.issues.mockResolvedValue([{ ...issue, state: "closed" }]);
      api.trackerDetails.mockResolvedValue({ ...details, state: "closed" });
    }
    render(<ProjectIssuesView {...props} />);
    const button = await screen.findByRole("button", {
      name: "Issue status, " + (closed ? "Closed" : "Open"),
    });
    fireEvent.keyDown(button, { key: "ArrowDown" });
    fireEvent.click(await screen.findByRole("menuitemradio", { name: closed ? "Open" : "Closed" }));
    await screen.findByText(closed ? /back to Open on GitLab/ : /Close this issue on GitLab/);
    expect(screen.queryByRole("radio", { name: "Duplicate" })).toBeNull();
    await press("Review");
    expect(api.updateTrackerDetails).not.toHaveBeenCalled();
    // The dialog's corner button is also named Close, so press the one whose text says it.
    fireEvent.click(await screen.findByText(closed ? "Reopen" : "Close"));
    expect(api.updateTrackerDetails).toHaveBeenCalledExactlyOnceWith(target, {
      viewer,
      revision: details.revision,
      operation: { action: closed ? "reopen" : "closeIssue" },
    });
  },
);

it("rejects a mismatched subgroup, fork URL, absent CI head or provider-specific operation", async () => {
  const lookup = (override: Partial<typeof pr>) =>
    trackerFieldLookup("pr", { ...pr, ...override }, props.checkout, webUrl, "work", false);
  expect(lookup({ ciHeadSha: undefined })).toBeUndefined();
  expect(lookup({ url: webUrl + "/pull/7" })).toBeUndefined();
  expect(lookup({ url: pr.url.replace("team", "elsewhere") })).toBeUndefined();
  await expect(lookup({})!.read("assignees", 1)).rejects.toThrow();
  const linked = trackerFieldLookup("issue", issue, props.checkout, webUrl, "work", false)!;
  await expect(linked.details(8)).rejects.toThrow();
  await expect(
    linked.update({
      viewer,
      revision: details.revision,
      operation: { action: "close", reason: "completed" },
    }),
  ).rejects.toThrow();
  api.profile = "other";
  await expect(linked.details()).rejects.toThrow();
  expect(api.trackerDetails).not.toHaveBeenCalled();
  expect(api.updateTrackerDetails).not.toHaveBeenCalled();
  expect(api.trackerFields).not.toHaveBeenCalled();
});
