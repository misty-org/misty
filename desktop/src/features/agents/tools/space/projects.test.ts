import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalToolRejected } from "@/features/agents/tools/host";
import { spaceTools } from "@/features/agents/tools/space_tools";
import { SPACES, call, refusedWith, serve } from "./test_routes";

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: vi.fn(),
}));
vi.mock("@/features/agents/tools/run_contexts", async (original) => ({
  ...(await original<object>()),
  runSpaceId: vi.fn(async () => "s1"),
}));
vi.mock("@/features/agents/personal/agent_account", async (original) => ({
  ...(await original<object>()),
  agentAccountId: () => "u-me",
}));

const tool = (name: string) => spaceTools[name]!;
const says = (words: string) => (error: unknown) =>
  (error as LocalToolRejected).message.includes(words);

const project = (id: string, extra: Record<string, unknown> = {}) => ({
  id,
  name: `Project ${id}`,
  summary: "",
  status: "planned",
  priority: "none",
  member_ids: [],
  team_ids: ["t1"],
  milestones: [],
  task_count: 0,
  done_count: 0,
  revision: 2,
  ...extra,
});

const LAUNCH = project("pr1", {
  name: "Launch",
  summary: "Ship it",
  status: "in_progress",
  health: "at_risk",
  lead_user_id: "u1",
  member_ids: ["u1", "u2"],
  team_ids: ["t1", "t2"],
  target_on: "2027-02-01",
  milestones: [{ id: "m1", name: "Beta", description: "", target_on: "2027-01-10" }],
  task_count: 4,
  done_count: 1,
});

const cycle = (number: number, starts: string, ends: string) => ({
  id: `c${number}`,
  team_id: "t1",
  number,
  name: "",
  starts_on: starts,
  ends_on: ends,
});

const task = (extra: Record<string, unknown> = {}) => ({
  id: "id-1",
  team_id: "t1",
  key: "WEB-1",
  title: "Fix it",
  description: "",
  status: "todo",
  priority: "none",
  label_ids: [],
  subtask_count: 0,
  subtasks_done: 0,
  revision: 5,
  ...extra,
});

const BASE = {
  ...SPACES,
  "GET /spaces/s1/teams": {
    teams: [
      { id: "t1", name: "Website", key: "WEB", task_count: 1, done_count: 0 },
      { id: "t2", name: "Ops", key: "OPS", task_count: 1, done_count: 0 },
    ],
  },
  "GET /spaces/s1/projects": {
    projects: [
      LAUNCH,
      project("pr2", { name: "Hiring", team_ids: ["t2"] }),
      project("pr3", { name: "Twice" }),
      project("pr4", { name: "Twice" }),
      project("pr5", { name: "Old", archived_at: "2026-01-01" }),
    ],
  },
  "GET /spaces/s1/team-cycles": {
    cycles: [
      cycle(1, "2020-01-01", "2020-01-14"),
      cycle(2, "2021-01-01", "2099-01-14"),
      { ...cycle(9, "2021-01-01", "2099-01-14"), team_id: "t2" },
    ],
  },
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe("projects", () => {
  it("lists the Space's live projects, or only a team's", async () => {
    serve(BASE);
    const all = (await call(tool("project.list"), {})) as { projects: { name: string }[] };
    expect(all.projects.map((item) => item.name)).toEqual(["Launch", "Hiring", "Twice", "Twice"]);
    expect(all.projects[0]).toEqual({
      id: "pr1",
      name: "Launch",
      summary: "Ship it",
      status: "in_progress",
      health: "at_risk",
      priority: "none",
      lead: { user_id: "u1" },
      teams: ["WEB", "OPS"],
      start_on: null,
      target_on: "2027-02-01",
      open: 3,
      done: 1,
    });
    const ops = (await call(tool("project.list"), { team: "ops" })) as typeof all;
    expect(ops.projects.map((item) => item.name)).toEqual(["Launch", "Hiring"]);
  });

  it("reads one with its description, milestones, updates and links", async () => {
    serve({
      ...BASE,
      "GET /spaces/s1/projects/pr1": {
        project: LAUNCH,
        description: "The plan",
        updates: [
          { id: "n", author_user_id: "u1", health: "at_risk", body: "Late", created_at: "b" },
        ],
        resources: [{ id: "l", url: "https://x.test", title: "Brief" }],
      },
    });
    await expect(call(tool("project.get"), { project: "launch" })).resolves.toMatchObject({
      project: { name: "Launch", description: "The plan", members: [{ user_id: "u1" }, {}] },
      milestones: [{ name: "Beta", target_on: "2027-01-10" }],
      updates: [{ by: { user_id: "u1" }, health: "at_risk", text: "Late", at: "b" }],
      links: [{ url: "https://x.test", title: "Brief" }],
    });
  });

  it("makes one for its teams", async () => {
    const calls = serve({
      ...BASE,
      "POST /spaces/s1/projects": project("pr9", { name: "Site" }),
    });
    await expect(
      call(tool("project.create"), {
        name: "Site",
        teams: ["WEB", "Ops", "web"],
        lead: "me",
        target_on: "2027-03-01",
      }),
    ).resolves.toEqual({ project: { id: "pr9", name: "Site", status: "planned" } });
    expect(calls.at(-1)!.body).toEqual({
      name: "Site",
      team_ids: ["t1", "t2"],
      lead_user_id: "u-me",
      target_on: "2027-03-01",
    });
    await expect(call(tool("project.create"), { name: "No team" })).rejects.toBeTruthy();
  });

  it("changes one at the revision it was read at, and clears what is asked", async () => {
    const calls = serve({
      ...BASE,
      "PATCH /spaces/s1/projects/pr1": { ...LAUNCH, status: "completed" },
    });
    await call(tool("project.update"), {
      project: "Launch",
      status: "completed",
      lead: "nobody",
      target_on: "none",
    });
    expect(calls.at(-1)!.body).toEqual({
      status: "completed",
      lead_user_id: "",
      target_on: "",
      revision: 2,
    });
    await expect(call(tool("project.update"), { project: "Launch" })).rejects.toBeTruthy();
    await expect(
      call(tool("project.update"), { project: "Launch", target_on: "Friday" }),
    ).rejects.toBeTruthy();
  });

  it("posts an update with its health", async () => {
    const calls = serve({ ...BASE, "POST /spaces/s1/projects/pr1/updates": {} });
    const input = { project: "pr1", health: "on_track", message: "Back on plan" };
    await expect(call(tool("project.add_update"), input)).resolves.toEqual({
      updated: "Launch",
      health: "on_track",
    });
    expect(calls.at(-1)!.body).toEqual({ health: "on_track", body: "Back on plan" });
    await expect(
      call(tool("project.add_update"), { ...input, health: "fine" }),
    ).rejects.toBeTruthy();
  });

  it("says when no project, or more than one, has the name", async () => {
    serve({ ...BASE, "PATCH /spaces/s1/projects/pr2": refusedWith(409) });
    await expect(call(tool("project.get"), { project: "Nope" })).rejects.toSatisfy(
      says("no project with that name"),
    );
    await expect(call(tool("project.get"), { project: "Twice" })).rejects.toSatisfy(
      says("more than one project"),
    );
    await expect(
      call(tool("project.update"), { project: "Hiring", name: "Hires" }),
    ).rejects.toSatisfy(says("read it again with project_get"));
  });
});

describe("a task's place", () => {
  it("narrows a list to a project and a cycle, and names them", async () => {
    serve({
      ...BASE,
      "GET /spaces/s1/tasks?team=t1&project=pr1&cycle=c2": {
        tasks: [task({ project_id: "pr1", estimate: 3 })],
      },
    });
    await expect(
      call(tool("task.list"), { team: "WEB", project: "Launch", cycle: "current" }),
    ).resolves.toMatchObject({
      tasks: [{ key: "WEB-1", team: "WEB", project: "Launch", estimate: 3 }],
    });
    await expect(call(tool("task.list"), { cycle: "1" })).rejects.toSatisfy(says("which team"));
  });

  it("files a task in a project, a milestone and a cycle, with its size", async () => {
    const calls = serve({ ...BASE, "POST /spaces/s1/tasks": task({ status: "triage" }) });
    await call(tool("task.create"), {
      team: "WEB",
      title: "Fix it",
      status: "triage",
      project: "Launch",
      milestone: "beta",
      cycle: "2",
      estimate: 0,
    });
    expect(calls.at(-1)!.body).toEqual({
      team_id: "t1",
      title: "Fix it",
      status: "triage",
      project_id: "pr1",
      milestone_id: "m1",
      cycle_id: "c2",
      estimate: 0,
    });
  });

  it("moves a task between milestones of its project, and takes it out", async () => {
    const open = (found: unknown) => ({ "GET /spaces/s1/tasks?team=t1": { tasks: [found] } });
    const routes = { ...BASE, "PATCH /spaces/s1/tasks/id-1": task() };
    const calls = serve({ ...routes, ...open(task({ project_id: "pr1" })) });
    await call(tool("task.update"), { task: "WEB-1", milestone: "Beta" });
    expect(calls.at(-1)!.body).toEqual({ milestone_id: "m1", revision: 5 });
    await call(tool("task.update"), { task: "WEB-1", project: "none", cycle: "none" });
    expect(calls.at(-1)!.body).toEqual({ project_id: "", cycle_id: "", revision: 5 });
    for (const wrong of [
      { milestone: "Gamma" },
      { project: "none", milestone: "Beta" },
      { project: "Hiring", milestone: "Beta" },
      { cycle: "9" },
      { estimate: 65 },
    ]) {
      await expect(call(tool("task.update"), { task: "WEB-1", ...wrong })).rejects.toBeTruthy();
    }
  });

  it("says when a task is a duplicate of another", async () => {
    const calls = serve({
      ...BASE,
      "GET /spaces/s1/tasks?team=t1": { tasks: [task(), task({ id: "id-2", key: "WEB-2" })] },
      "POST /spaces/s1/tasks/id-1/relations": {},
      "GET /spaces/s1/tasks/id-1": {
        task: task({ project_id: "pr1", milestone_id: "m1", cycle_id: "c1" }),
        subtasks: [],
        comments: [],
        activity: [],
        relations: [
          {
            id: "r",
            kind: "duplicate",
            direction: "in",
            task: { id: "id-2", key: "WEB-2", title: "Same", status: "canceled" },
          },
        ],
      },
      "GET /spaces/s1/team-setups": { setups: [] },
    });
    await call(tool("task.relate"), { task: "WEB-1", other: "WEB-2", kind: "duplicated_by" });
    expect(calls.at(-1)!.body).toEqual({ task_id: "id-2", kind: "duplicated_by" });
    await expect(call(tool("task.get"), { task: "WEB-1" })).resolves.toMatchObject({
      task: { project: "Launch", milestone: "Beta", cycle: "Cycle 1" },
      relations: [{ kind: "duplicated_by", task: "WEB-2" }],
    });
  });
});
