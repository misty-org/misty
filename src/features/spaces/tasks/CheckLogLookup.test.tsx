import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { deferred } from "@/tests/deferred";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { checkLogLookup } from "./check_log_lookup";

const api = vi.hoisted(() => ({
  generation: 3,
  profile: "desktop",
  account: "me",
  space: "work",
  pullRequests: vi.fn(),
  checkDetails: vi.fn(),
  rerunCheck: vi.fn(),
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
const check = {
  name: "Linux",
  url: webUrl + "/actions/runs/32/job/5",
  status: "fail",
  providerStatus: "FAILURE",
};
const pr = {
  number: 7,
  title: "PR",
  url: webUrl + "/pull/7",
  headSha: "a".repeat(40),
  headRef: "fix",
  baseRef: "main",
  state: "OPEN",
  author: "dev",
  isDraft: false,
  checks: [check],
  reviewComments: [],
};
const target = {
  account: "me",
  folder: props.checkout,
  remote: webUrl,
  number: 7,
  url: pr.url,
  headSha: pr.headSha,
  name: check.name,
  checkUrl: check.url,
};
const job = { id: 5, name: "Tests", state: "failure", failedSteps: ["Lint"] };
const viewer = { login: "viewer", id: 15 };
const answer = {
  jobs: [job],
  selected: 5,
  hasMore: false,
  excerpt: { text: "error: <script>test</script>", truncated: true },
  viewer,
  logUnavailable: false,
};
const click = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(api, { generation: 3, profile: "desktop", account: "me", space: "work" });
  api.pullRequests.mockResolvedValue([pr]);
  api.checkDetails.mockResolvedValue(answer);
  api.reviewThreads.mockResolvedValue({ threads: [], next: null });
  api.rerunCheck.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  expect(api.open).not.toHaveBeenCalled();
});

it("loads a bounded job log only on demand and requires confirmation for a single provider retry", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await screen.findByRole("button", { name: "View logs for Linux" });
  expect(api.checkDetails).not.toHaveBeenCalled();
  await click("View logs for Linux");
  const log = await screen.findByLabelText("Job log");
  expect(log.textContent).toBe(answer.excerpt.text);
  expect(log.querySelector("script")).toBeNull();
  expect(screen.getByText("Lint")).toBeTruthy();
  expect(api.checkDetails).toHaveBeenCalledExactlyOnceWith(target, undefined);
  await click("Rerun job");
  expect(await screen.findByText(/@viewer.*dependent jobs/)).toBeTruthy();
  expect(api.rerunCheck).not.toHaveBeenCalled();
  await click("Rerun job");
  await waitFor(() => expect(api.rerunCheck).toHaveBeenCalledExactlyOnceWith(target, job, viewer));
  await waitFor(() => expect(api.pullRequests).toHaveBeenCalledTimes(2));
});

it("keeps the external link and draft available after an unavailable read, then retries just the log", async () => {
  api.checkDetails.mockRejectedValueOnce(new Error("private provider stderr"));
  render(<ProjectPullRequestsView {...props} />);
  await click("View logs for Linux");
  await screen.findByText(/Couldn’t verify this job/);
  expect(document.body.textContent).not.toContain("provider stderr");
  expect(screen.getByRole("button", { name: "Open Linux" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Draft check fix" })).toBeTruthy();
  await click("Retry");
  await screen.findByLabelText("Job log");
  expect(api.checkDetails).toHaveBeenCalledTimes(2);
  expect(api.rerunCheck).not.toHaveBeenCalled();
});

it("rejects an account switch during the read and never exposes the previous log", async () => {
  const pending = deferred<typeof answer>();
  api.checkDetails.mockReturnValueOnce(pending.promise);
  render(<ProjectPullRequestsView {...props} />);
  await click("View logs for Linux");
  await waitFor(() => expect(api.checkDetails).toHaveBeenCalledTimes(1));
  api.generation++;
  await act(async () => pending.resolve(answer));
  expect(screen.queryByLabelText("Job log")).toBeNull();
  expect(api.rerunCheck).not.toHaveBeenCalled();
});

it("does not issue a write if the profile changed after opening confirmation", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await click("View logs for Linux");
  await click("Rerun job");
  await screen.findByText(/@viewer/);
  api.profile = "other";
  await click("Rerun job");
  await screen.findByText("Refresh checks before retrying this job.");
  expect(api.rerunCheck).not.toHaveBeenCalled();
});

it("clears a selected job’s output when switching Spaces", async () => {
  render(<ProjectPullRequestsView {...props} />);
  await click("View logs for Linux");
  await screen.findByLabelText("Job log");
  act(() => {
    api.space = "other";
    api.invalidate();
  });
  expect(screen.queryByLabelText("Job log")).toBeNull();
  expect(screen.queryByRole("button", { name: "Rerun job" })).toBeNull();
});

it("gates external, duplicate, secret-bearing and malformed links, and verifies GitLab pipeline identity", async () => {
  for (const url of [
    "https://other.com/org/repo/actions/runs/32",
    webUrl + "/actions/runs/1/job/../5",
    webUrl + "/actions/runs/1/job/2?token=private",
    webUrl + "/actions/runs/0",
    webUrl + "/actions/runs/2/job/-3",
  ]) {
    expect(
      checkLogLookup(
        { ...pr, checks: [{ ...check, url }] },
        props.checkout,
        webUrl,
        "work",
        false,
      )?.(check.name, url),
    ).toBeUndefined();
  }
  expect(
    checkLogLookup(
      { ...pr, checks: [check, check] },
      props.checkout,
      webUrl,
      "work",
      false,
    )?.(check.name, check.url),
  ).toBeUndefined();
  expect(
    checkLogLookup({ ...pr, headSha: "" }, props.checkout, webUrl, "work", false),
  ).toBeUndefined();
  const remote = "https://gitlab.com/group/org/repo";
  const url = remote + "/-/pipelines/33";
  const mr = {
    ...pr,
    url: remote + "/-/merge_requests/7",
    headSha: undefined,
    ciHeadSha: pr.headSha,
    checks: [{ ...check, url }],
  };
  const selected = checkLogLookup(mr, props.checkout, remote, "work", false)?.(check.name, url);
  expect(selected?.provider).toBe("GitLab");
  await selected!.read(5);
  expect(api.checkDetails).toHaveBeenCalledExactlyOnceWith(
    { ...target, remote, url: mr.url, checkUrl: url },
    5,
  );
  await expect(selected!.read(100)).rejects.toThrow(/changed/);
  const closed = checkLogLookup(
    { ...mr, state: "closed" },
    props.checkout,
    remote,
    "work",
    false,
  )?.(check.name, url);
  await expect(closed!.rerun(job, viewer)).rejects.toThrow(/Reopen/);
  expect(api.rerunCheck).not.toHaveBeenCalled();
});
