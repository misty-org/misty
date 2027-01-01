import { expect, it, vi } from "vitest";
import { repositoryForgeAPI } from "./repositoryForgeApi";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@api/native/invoke", () => ({ invoke }));

it("uses the same pinned list command and carries only the selected continuation", async () => {
  const remote = "https://gitlab.com/org/group/repo";
  await repositoryForgeAPI.trackerList("person", null, remote, "issues", "all");
  await repositoryForgeAPI.trackerList("person", null, remote, "issues", "all", "2");
  const args = { account: "person", folder: null, remote, kind: "issues", filter: "all" };
  expect(invoke.mock.calls).toEqual([
    ["repo_tracker_list", args],
    ["repo_tracker_list", { ...args, cursor: "2" }],
  ]);
});

it("sends only the numeric identity and URL to the scoped native item lookup", async () => {
  invoke.mockClear();
  const remote = "https://github.com/org/repo";
  const args = { account: "person", folder: "/repo", remote, filter: "closed" };
  const selection = {
    number: 32,
    url: remote + "/pull/32",
    projectId: "unrelated",
    tracker: { account: "other" },
  };
  await repositoryForgeAPI.trackerPullRequest("person", "/repo", remote, "closed", selection);
  await repositoryForgeAPI.trackerIssue("person", "/repo", remote, "closed", {
    ...selection,
    url: remote + "/issues/32",
  });
  expect(invoke.mock.calls).toEqual([
    ["repo_tracker_list", { ...args, kind: "prs", item: { number: 32, url: selection.url } }],
    [
      "repo_tracker_list",
      { ...args, kind: "issues", item: { number: 32, url: remote + "/issues/32" } },
    ],
  ]);
});

it("keeps CI log reads and confirmed reruns on separate commands with the same scoped job", async () => {
  invoke.mockClear();
  const target = {
    folder: "/checkout",
    account: "a",
    remote: "https://github.com/a/b",
    number: 3,
    url: "https://github.com/a/b/pull/3",
    headSha: "a".repeat(40),
    name: "Tests",
    checkUrl: "https://github.com/a/b/actions/runs/1/job/2",
  };
  const job = { id: 2, name: "Tests", state: "failure", failedSteps: ["lint"] };
  const viewer = { id: 3, login: "dev" };
  await repositoryForgeAPI.checkDetails(target);
  await repositoryForgeAPI.checkDetails(target, 2);
  await repositoryForgeAPI.rerunCheck(target, job, viewer);
  expect(invoke.mock.calls).toEqual([
    ["repo_pr_check_details", { target, jobId: null }],
    ["repo_pr_check_details", { target, jobId: 2 }],
    ["repo_pr_rerun_check", { target, job, viewer }],
  ]);
});
