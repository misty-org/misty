import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { deferred } from "@/tests/deferred";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { reviewerLookup } from "./reviewer_lookup";

const api = vi.hoisted(() => ({
  generation: 3,
  profile: "desktop",
  account: "me",
  space: "work",
  pullRequests: vi.fn(),
  reviewers: vi.fn(),
  changeReviewer: vi.fn(),
  reviewThreads: vi.fn(),
  invalidate: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: () => null,
  draftRequestForLocalAgent: api.open,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: api.profile }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: (fn: () => void) => {
    api.invalidate.mockImplementation(fn);
    return () => api.invalidate.mockReset();
  },
}));
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));
const webUrl = "https://github.com/org/repo";
const props = {
  checkout: "/approved/repo",
  spaceId: "work",
  repoLabel: "repo",
  webUrl,
  defaultBranch: "main",
};
const target = {
  account: "me",
  folder: props.checkout,
  remote: webUrl,
  url: webUrl + "/pull/7",
  number: 7,
  headSha: "a".repeat(40),
};
const pr = {
  title: "Review",
  url: target.url,
  number: 7,
  headSha: target.headSha,
  headRef: "fix",
  baseRef: "main",
  author: "dev",
  isDraft: false,
  state: "OPEN",
  checks: [],
};
const requested = [{ id: 4, login: "existing" }];
const person = { id: 7, login: "person" };
const viewer = { id: 1, login: "viewer" };
const page = {
  requested,
  viewer,
  candidates: [...requested, person, { id: 9, login: "DEV" }, { id: 7, login: "PERSON" }],
  hasMore: false,
};
const click = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
const manage = async () => {
  render(<ProjectPullRequestsView {...props} />);
  await click("Manage reviewers");
};
const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.resetAllMocks();
  Object.assign(api, { generation: 3, profile: "desktop", account: "me", space: "work" });
  api.pullRequests.mockResolvedValue([pr]);
  api.reviewers.mockResolvedValue(page);
  api.changeReviewer.mockResolvedValue(undefined);
  api.reviewThreads.mockResolvedValue({ threads: [], next: null });
});
afterEach(() => {
  cleanup();
  if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  expect(api.open).not.toHaveBeenCalled();
});

it("lazily lists reviewers, filters loaded pages and requires a separate confirmation for a request", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await screen.findByRole("button", { name: "Manage reviewers" });
  expect(api.reviewers).not.toHaveBeenCalled();
  await click("Manage reviewers");
  const input = await screen.findByRole("combobox", { name: "Find reviewer" });
  expect(api.reviewers).toHaveBeenCalledExactlyOnceWith(target, 1);
  expect(screen.getAllByRole("option")).toHaveLength(2);
  expect(screen.queryByText("@DEV")).toBeNull();
  fireEvent.change(input, { target: { value: "@pers" } });
  expect(screen.getAllByRole("option")).toHaveLength(1);
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  await screen.findByText(/@person using @viewer/);
  expect(api.changeReviewer).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Back" })).toBe(document.activeElement);
  await click("Back");
  expect(screen.getByRole("combobox")).toBe(document.activeElement);
  expect(api.changeReviewer).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByText("@person"));
  await click("Request review");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(api.changeReviewer).toHaveBeenCalledExactlyOnceWith(target, {
    page: 1,
    viewer,
    person,
    expected: requested,
    action: "request",
  });
});

it("loads inherited GitLab members, uses the MR revision and preserves the selected page", async () => {
  const remote = "https://gitlab.com/example/group/repo";
  const url = remote + "/-/merge_requests/7";
  const headSha = "b".repeat(40);
  const next = { id: 40, login: "next" };
  api.pullRequests.mockResolvedValue([{ ...pr, state: "opened", ciHeadSha: headSha, url }]);
  api.reviewers
    .mockResolvedValueOnce({ ...page, hasMore: true })
    .mockResolvedValueOnce({ ...page, candidates: [next] });
  render(<ProjectPullRequestsView {...props} webUrl={remote} />);
  await click("Manage reviewers");
  await click("Load more");
  fireEvent.click(await screen.findByText("@next"));
  await click("Request review");
  const exact = { ...target, remote, url, headSha };
  expect(api.reviewers).toHaveBeenLastCalledWith(exact, 2);
  expect(api.changeReviewer).toHaveBeenCalledExactlyOnceWith(exact, {
    page: 2,
    viewer,
    person: next,
    expected: requested,
    action: "request",
  });
});

it("rereads after an unconfirmed removal and never retries a write automatically", async () => {
  api.changeReviewer.mockRejectedValue(new Error("/private/token"));
  await manage();
  fireEvent.click(await screen.findByText("@existing"));
  expect(api.changeReviewer).not.toHaveBeenCalled();
  await click("Remove request");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(api.changeReviewer).toHaveBeenCalledExactlyOnceWith(target, {
    page: 1,
    viewer,
    person: requested[0],
    expected: requested,
    action: "remove",
  });
  expect(screen.queryByText(/private\/token/)).toBeNull();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Manage reviewers" })).toBe(document.activeElement),
  );
});

it("refuses a changed viewer between pages and allows starting over from page one", async () => {
  api.reviewers
    .mockResolvedValueOnce({ ...page, hasMore: true })
    .mockResolvedValueOnce({ ...page, viewer: { ...viewer, id: 6 } });
  await manage();
  await click("Load more");
  await screen.findByText(/Couldn’t load the current reviewers/);
  expect(screen.queryByText("@existing")).toBeNull();
  await click("Try again");
  await screen.findByText("@person");
  expect(api.reviewers).toHaveBeenLastCalledWith(target, 1);
  expect(api.changeReviewer).not.toHaveBeenCalled();
});

it("preserves the read-only list if the provider cannot establish the account", async () => {
  api.reviewers.mockResolvedValue({ ...page, viewer: null });
  await manage();
  await screen.findByText(/Sign in to the provider/);
  for (const option of screen.getAllByRole("option"))
    expect(option.getAttribute("aria-disabled")).toBe("true");
  expect(api.changeReviewer).not.toHaveBeenCalled();
});

it("dismisses a pending confirmation when switching Space and ignores late responses", async () => {
  await manage();
  fireEvent.click(await screen.findByText("@person"));
  await screen.findByRole("button", { name: "Request review" });
  api.space = "other";
  act(() => api.invalidate());
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.changeReviewer).not.toHaveBeenCalled();
});

it("does not apply an in-flight response to another owner", async () => {
  const pending = deferred<typeof page>();
  api.reviewers.mockReturnValueOnce(pending.promise);
  const request = reviewerLookup(pr, props.checkout, webUrl, "work", false)!.read(1);
  api.generation++;
  pending.resolve(page);
  await expect(request).rejects.toThrow(/original review/);
});

it("uses the owner from the prompt, never a later profile, and refuses malformed targets", async () => {
  const source = reviewerLookup(pr, props.checkout, webUrl, "work", false)!;
  for (const candidate of [
    { ...pr, state: "merged" },
    { ...pr, url: pr.url + "2" },
    { ...pr, headSha: "bad" },
  ])
    expect(reviewerLookup(candidate, props.checkout, webUrl, "work", false)).toBeUndefined();
  for (const n of [0, -1, 1.5, 101]) await expect(source.read(n)).rejects.toThrow();
  const choice = { action: "request" as const, viewer, page: 1, person, expected: requested };
  await expect(source.change({ ...choice, person: requested[0] })).rejects.toThrow();
  await expect(source.change({ ...choice, person: { ...person, login: "DEV" } })).rejects.toThrow();
  await expect(source.change({ ...choice, action: "remove" })).rejects.toThrow();
  api.profile = "other";
  await expect(source.change(choice)).rejects.toThrow(/original review/);
  expect(api.reviewers).not.toHaveBeenCalled();
  expect(api.changeReviewer).not.toHaveBeenCalled();
});
it("pins the review owner, holds a pending write and ignores repeat activation", async () => {
  const pending = deferred<void>();
  api.changeReviewer.mockReturnValueOnce(pending.promise);
  await manage();
  fireEvent.click(await screen.findByText("@person"));
  expect(await screen.findByText(/org\/repo#7.*aaaaaaaa/)).toBeTruthy();
  const submit = await screen.findByRole("button", { name: "Request review" });
  fireEvent.click(submit);
  fireEvent.click(submit);
  fireEvent.keyDown(submit, { key: "Escape" });
  expect(screen.getByRole("dialog")).toBeTruthy();
  expect(api.changeReviewer).toHaveBeenCalledOnce();
  await act(async () => pending.resolve());
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
});

it("rejects ambiguous requested users and accepts legitimate provider bot logins", async () => {
  const source = reviewerLookup(pr, props.checkout, webUrl, "work", false)!;
  api.reviewers.mockResolvedValueOnce({
    ...page,
    requested: [...requested, { id: 47, login: "EXISTING" }],
  });
  await expect(source.read(1)).rejects.toThrow(/unavailable/);
  const bot = { id: 50, login: "reviewer[bot]" };
  api.reviewers.mockResolvedValueOnce({ ...page, requested: [bot] });
  expect((await source.read(1)).requested).toEqual([bot]);
  expect(api.changeReviewer).not.toHaveBeenCalled();
});

it("returns focus to the launcher after closing the reviewer picker", async () => {
  await manage();
  const input = await screen.findByRole("combobox", { name: "Find reviewer" });
  fireEvent.keyDown(input, { key: "Escape" });
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Manage reviewers" })).toBe(document.activeElement),
  );
});

it("does not steal focus on a changed revision after a denied reviewer change", async () => {
  api.changeReviewer.mockRejectedValue(new Error("denied"));
  await manage();
  fireEvent.click(await screen.findByText("@person"));
  api.pullRequests.mockResolvedValue([{ ...pr, headSha: "b".repeat(40) }]);
  await click("Request review");
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
  expect(await screen.findByRole("button", { name: "Manage reviewers" })).not.toBe(
    document.activeElement,
  );
});

const engineering = { id: 4, login: "org/engineering" };
const support = { id: person.id, login: "org/support" };
const github = { ...page, teamsAvailable: true };
it("discards a previous team choice during or after an unsuccessful next-page refresh", async () => {
  const source = reviewerLookup(pr, props.checkout, webUrl, "work", false)!;
  const later = deferred<typeof github>();
  api.reviewers
    .mockResolvedValueOnce({ ...github, candidates: [support], hasMore: true })
    .mockReturnValueOnce(later.promise);
  await source.read(1);
  const choice = {
    action: "request" as const,
    person: support,
    viewer,
    expected: requested,
    page: 1,
  };
  const pending = source.read(2);
  await expect(source.change(choice)).rejects.toThrow(/Refresh/);
  later.resolve({ ...github, viewer: { ...viewer, id: 3 } });
  await expect(pending).rejects.toThrow(/unavailable/);
  await expect(source.change(choice)).rejects.toThrow(/Refresh/);
  expect(api.changeReviewer).not.toHaveBeenCalled();
});
it("keeps overlapping team and user IDs distinct and confirms the exact team from its own page", async () => {
  api.reviewers
    .mockResolvedValueOnce({ ...github, candidates: [person, engineering], hasMore: true })
    .mockResolvedValueOnce({ ...github, candidates: [support, engineering] });
  await manage();
  expect(await screen.findByText("@org/engineering")).toBeTruthy();
  expect(screen.getByText("@existing")).toBeTruthy();
  await click("Load more");
  await screen.findByText("@org/support");
  expect(screen.getByText("@person")).toBeTruthy();
  expect(screen.getAllByText("Team")).toHaveLength(2);
  const search = screen.getByRole("combobox", { name: "Find reviewer" });
  fireEvent.change(search, { target: { value: "@Org/sup" } });
  expect(screen.getAllByRole("option")).toHaveLength(1);
  fireEvent.keyDown(search, { key: "ArrowDown" });
  fireEvent.keyDown(search, { key: "Enter" });
  await screen.findByText(/team @org\/support using @viewer.*notify team members/);
  expect(api.changeReviewer).not.toHaveBeenCalled();
  await click("Request review");
  await waitFor(() =>
    expect(api.changeReviewer).toHaveBeenCalledExactlyOnceWith(target, {
      action: "request",
      expected: requested,
      viewer,
      person: support,
      page: 2,
    }),
  );
});

it("allows explicit removal from an exact requested snapshot even when teams cannot be listed", async () => {
  const expected = [...requested, engineering];
  api.reviewers.mockResolvedValue({ ...page, requested: expected, teamsAvailable: false });
  await manage();
  await screen.findByText(/GitHub couldn’t list teams/);
  expect(screen.getByText("@existing")).toBeTruthy();
  expect(screen.getByText("@person")).toBeTruthy();
  fireEvent.click(screen.getByText("@org/engineering"));
  await screen.findByText(/Remove the review request for team @org\/engineering using @viewer/);
  expect(api.changeReviewer).not.toHaveBeenCalled();
  await click("Remove request");
  await waitFor(() =>
    expect(api.changeReviewer).toHaveBeenCalledExactlyOnceWith(target, {
      action: "remove",
      expected,
      viewer,
      person: engineering,
      page: 1,
    }),
  );
});

it("rejects wrong owners, invalid team slugs, team viewers, unlisted teams and GitLab team data", async () => {
  const source = reviewerLookup(pr, props.checkout, webUrl, "work", false)!;
  for (const login of [
    "other/support",
    "org/-ops",
    "org/.ops",
    "org/one/two",
    "org/x?target",
    "org/" + "x".repeat(101),
  ]) {
    api.reviewers.mockResolvedValueOnce({ ...github, candidates: [{ ...support, login }] });
    await expect(source.read(1)).rejects.toThrow(/unavailable/);
  }
  for (const result of [
    { ...github, viewer: support },
    { ...github, teamsAvailable: false, candidates: [support] },
    { ...github, requested: [support, { ...engineering, id: support.id }] },
    { ...github, requested: [support, { ...engineering, login: "ORG/SUPPORT" }] },
  ]) {
    api.reviewers.mockResolvedValueOnce(result);
    await expect(source.read(1)).rejects.toThrow(/unavailable/);
  }
  const remote = "https://gitlab.com/org/repo";
  const gl = reviewerLookup(
    { ...pr, ciHeadSha: pr.headSha, url: remote + "/-/merge_requests/7" },
    props.checkout,
    remote,
    "work",
    false,
  )!;
  api.reviewers.mockResolvedValueOnce({ ...page, requested: [support] });
  await expect(gl.read(1)).rejects.toThrow(/unavailable/);
  api.reviewers.mockResolvedValueOnce({ ...github, candidates: [support] });
  await source.read(1);
  const choice = {
    action: "request" as const,
    viewer,
    expected: requested,
    person: support,
    page: 1,
  };
  for (const change of [
    { ...choice, page: 2 },
    { ...choice, person: engineering },
    { ...choice, viewer: engineering },
    { ...choice, person: { ...support, login: "org/injected" } },
    { ...choice, expected: [] },
  ])
    await expect(source.change(change)).rejects.toThrow(/Refresh/);
  expect(api.changeReviewer).not.toHaveBeenCalled();
});

it("accepts 50 GitHub users plus 50 teams and enforces each limit independently", async () => {
  const source = reviewerLookup(
    pr,
    props.checkout,
    "https://github.com/ORG/repo.git",
    "work",
    false,
  )!;
  const users = Array.from({ length: 50 }, (_, i) => ({ id: i + 11, login: "user" + i }));
  const teams = users.map(({ id, login }) => ({ id, login: "org/" + login }));
  api.reviewers.mockResolvedValueOnce({ ...github, candidates: [...users, ...teams] });
  expect((await source.read(1)).candidates).toHaveLength(100);
  for (const candidates of [
    [...users, person],
    [...teams, support],
  ]) {
    api.reviewers.mockResolvedValueOnce({ ...github, candidates });
    await expect(source.read(1)).rejects.toThrow(/unavailable/);
  }
});
