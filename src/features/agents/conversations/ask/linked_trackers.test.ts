import { beforeEach, expect, it, vi } from "vitest";
import {
  itemKey,
  threadKey,
  trackerItem,
  validRows,
  type TrackerQuery,
} from "./linked_tracker_keys";
import { privateTrackerLinks, trackerOwner, type LinkCommand } from "./linked_trackers";
import { takeLinkedTracker } from "./linked_tracker_route";

const state = vi.hoisted(() => ({
  session: 1,
  account: "owner",
  space: "s",
  profile: "personal",
  window: "w",
  read: vi.fn(),
  save: vi.fn(),
  projects: vi.fn(),
  threads: vi.fn(),
  open: vi.fn(),
  entries: new Map<string, unknown>(),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => state.account,
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => state.account,
  readAPISessionGeneration: () => state.session,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: state.profile }),
  spaceWindow: () => ({ spaceId: state.space }),
  currentWindowId: () => state.window,
}));
vi.mock("@/features/agents/channel-threads/thread_route", () => ({
  agentThreadPath: (s: string, c: string, t: string) => s + "/" + c + "/" + t,
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: state.open }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spaceProjects: state.projects,
}));
vi.mock("./local_agent_draft", () => ({ listLocalAgentDraftTargets: state.threads }));
vi.mock("@/features/agents/context-panel/folders/device_state", () => ({
  readDeviceState: state.read,
  updateDeviceState: state.save,
}));
const project = {
  id: "p",
  space_id: "s",
  role: "member",
  repository_url: "git@github.com:team/app.git",
};
const target = { agentId: "bot", channelId: "private", threadId: "t", projectId: "p" };
const one = { ...target, spaceId: "s", agentName: "Ada", threadName: "Secret work" };
const two = { ...one, threadId: "other", threadName: "Other work" };
const issue = trackerItem("p", "issue", "https://github.com/team/app/issues/12", 12)!;
const pr = trackerItem("p", "pr", "https://github.com/team/app/pull/12", 12)!;
const open = (query: TrackerQuery, cmd?: LinkCommand) =>
  privateTrackerLinks(trackerOwner("s")!, query, () => true, cmd);
const link = { kind: "link" as const, id: threadKey(target) };
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(state, {
    session: 1,
    account: "owner",
    space: "s",
    profile: "personal",
    window: "w",
  });
  state.entries.clear();
  state.projects.mockResolvedValue({ projects: [project] });
  state.threads.mockResolvedValue([one, two]);
  state.read.mockImplementation(async (key) => state.entries.get(key) ?? null);
  state.save.mockImplementation(async (key, seed, reduce) => {
    const next = reduce(state.entries.get(key) ?? seed());
    // The native settings commit accepts top-level objects only.
    if (!next || typeof next !== "object" || Array.isArray(next))
      throw Error("Invalid settings state");
    state.entries.set(key, next);
    return next;
  });
});

it("persists many-to-many typed identities without titles, bodies, credentials or paths", async () => {
  expect((await open(issue)).available.map((r) => r.label)).toEqual(["Secret work", "Other work"]);
  await open(issue, link);
  await open(pr, link);
  await open(issue, { ...link, id: threadKey(two) });
  expect((await open(issue)).linked).toHaveLength(2);
  expect((await open(target)).linked.map((r) => r.label)).toEqual([
    "Issue #12",
    "Pull request #12",
  ]);
  const rows = validRows(([...state.entries.values()][0] as { links: unknown }).links);
  expect(rows).toHaveLength(3);
  expect(rows[0]).toEqual({ ...issue, ...target });
  expect(JSON.stringify(rows)).not.toMatch(/Secret|Other work|Ada|https:|git@/);
  expect(state.open).not.toHaveBeenCalled();
  await open(issue, { kind: "open", id: link.id });
  expect(state.open).toHaveBeenCalledExactlyOnceWith("s/private/t", true);
  await open(target, { kind: "unlink", id: itemKey(issue) });
  expect((await open(issue)).linked.map((r) => r.label)).toEqual(["Other work"]);
  expect((await open(pr)).linked).toHaveLength(1);
  await open(pr, { kind: "unlink", id: link.id });
  expect((await open(target)).linked).toHaveLength(0);
});
it("opens a one-use exact reverse link with no repository or thread in the route", async () => {
  await open(pr, link);
  await open(target, { kind: "open", id: itemKey(pr) });
  const [route, newTab] = state.open.mock.calls[0]!;
  expect(newTab).toBe(true);
  expect(route).toMatch(/^\/spaces\/s\/tasks\?project=p&surface=prs&linkedItem=/);
  expect(route).not.toMatch(/private|github|team|Secret/);
  const nonce = new URL(route, "https://fixture.invalid").searchParams.get("linkedItem")!;
  expect(takeLinkedTracker(nonce, "s", "prs", project)).toEqual({
    projectId: "p",
    number: 12,
    filter: "all",
    url: "https://github.com/team/app/pull/12",
    tracker: { account: "owner", remote: project.repository_url },
  });
  expect(takeLinkedTracker(nonce, "s", "prs", project)).toBeUndefined();
});
it("keeps GitLab group and subgroup, kind and project independent", async () => {
  const other = { ...project, repository_url: "https://gitlab.com/g/sub/a.git" };
  state.projects.mockResolvedValue({ projects: [other] });
  const mr = trackerItem("p", "pr", "https://gitlab.com/g/sub/a/-/merge_requests/42", 42)!;
  const task = trackerItem("p", "issue", "https://gitlab.com/g/sub/a/-/issues/42", 42)!;
  expect((await open(mr, link)).linked).toHaveLength(1);
  expect((await open(task)).linked).toHaveLength(0);
  expect((await open(target)).linked[0]?.label).toBe("Merge request #42");
  await expect(open({ ...mr, projectId: "other" })).rejects.toThrow();
});
it.each([
  "account",
  "session",
  "space",
  "window",
  "profile",
  "project",
  "remote",
  "archived",
  "role",
  "thread",
  "duplicate",
  "active",
])("cannot open or unlink after %s changes", async (reason) => {
  const owner = trackerOwner("s")!;
  await open(issue, link);
  if (reason === "account") state.account = "other";
  if (reason === "space") state.space = "other";
  if (reason === "profile") state.profile = "other";
  if (reason === "window") state.window = "other";
  if (reason === "session") state.session++;
  if (reason === "thread") state.threads.mockResolvedValue([two]);
  if (reason === "duplicate") state.threads.mockResolvedValue([one, one]);
  if (reason === "remote")
    state.projects.mockResolvedValue({
      projects: [{ ...project, repository_url: "https://github.com/fork/app" }],
    });
  if (reason === "project") state.projects.mockResolvedValue({ projects: [] });
  if (reason === "role")
    state.projects.mockResolvedValue({ projects: [{ ...project, role: "viewer" }] });
  if (reason === "archived")
    state.projects.mockResolvedValue({ projects: [{ ...project, archived_at: "now" }] });
  for (const kind of ["open", "unlink"] as const)
    await expect(
      privateTrackerLinks(owner, issue, () => reason !== "active", { kind, id: link.id }),
    ).rejects.toThrow();
  expect(state.open).not.toHaveBeenCalled();
  expect(state.save).toHaveBeenCalledTimes(1);
});
it("rechecks ownership after a slow lookup and keeps references in the original profile", async () => {
  await open(pr, link);
  state.threads.mockImplementationOnce(async () => {
    state.profile = "other";
    return [one];
  });
  await expect(open(pr, { kind: "open", id: link.id })).rejects.toThrow();
  expect((await open(pr)).linked).toEqual([]);
  expect(state.open).not.toHaveBeenCalled();
});
it("cannot treat untrusted URLs or damaged local records as navigable targets", () => {
  for (const url of [
    "https://gitlab.com/g/sub/a/-/issues/4",
    "https://github.com/user/repo/issues/12?auth=1",
    "https://github.com/../a/issues/12",
    "https://evil@github.com/g/a/issues/12",
    "https://github.com/g/a/pull/12",
  ])
    expect(trackerItem("p", "issue", url, 12)).toBeUndefined();
  expect(() => validRows([{ ...issue, ...target, repository: "https://other.com/foo" }])).toThrow();
});
it("preserves links added concurrently in another window without duplicate references", async () => {
  state.save.mockImplementationOnce(async (scope, _seed, merge) => {
    const current = { links: [{ ...pr, ...target }] };
    const committed = merge(current);
    state.entries.set(scope, committed);
    expect(merge(committed)).toBe(committed);
    return committed;
  });
  await open(issue, link);
  expect((await open(target)).linked).toHaveLength(2);
});
it.each(["remote", "session", "surface", "project", "member"])(
  "rejects an outdated reverse-link handoff after %s changes",
  async (reason) => {
    await open(issue, link);
    await open(target, { kind: "open", id: itemKey(issue) });
    const id = new URL(state.open.mock.calls[0]![0], "https://test.invalid").searchParams.get(
      "linkedItem",
    )!;
    const destination = { ...project };
    if (reason === "remote") destination.repository_url = "https://github.com/other/repo";
    if (reason === "session") state.session++;
    if (reason === "project") destination.id = "other";
    if (reason === "member") destination.role = "viewer";
    expect(
      takeLinkedTracker(id, "s", reason === "surface" ? "prs" : "issues", destination),
    ).toBeUndefined();
  },
);
