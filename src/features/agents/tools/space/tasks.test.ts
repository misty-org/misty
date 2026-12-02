import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalToolRejected } from "@/features/agents/tools/host";
import { spaceTools } from "@/features/agents/tools/space_tools";
import { SPACES, call, refusedWith, serve } from "./test_routes";

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: vi.fn(),
}));

const run = vi.hoisted(() => ({ agentId: "ag1" }));
vi.mock("@/features/agents/tools/run_contexts", async (original) => ({
  ...(await original<object>()),
  runSpaceId: vi.fn(async () => "s1"),
  loadRunEntry: vi.fn(async () =>
    run.agentId ? { agentId: run.agentId, conversationId: "th1" } : null,
  ),
}));

const tool = (name: string) => spaceTools[name]!;
const refusal = (error: unknown) => (error as LocalToolRejected).message;

const WEB = {
  id: "p1",
  name: "Website",
  key: "WEB",
  github_repo: "misty-org/web",
  task_count: 5,
  done_count: 2,
};
const OPS = { id: "p2", name: "Ops", key: "OPS", github_repo: "", task_count: 1, done_count: 0 };
const OLD = { ...OPS, id: "p3", key: "OLD", name: "Old", archived_at: "2026-01-01" };

function task(key: string, extra: Record<string, unknown> = {}) {
  return {
    id: `id-${key}`,
    project_id: "p1",
    key,
    title: `Title ${key}`,
    description: "",
    status: "todo",
    priority: "none",
    label_ids: [],
    subtask_count: 0,
    subtasks_done: 0,
    pull_requests: [],
    revision: 3,
    updated_at: "2026-11-30",
    ...extra,
  };
}

const projects = { "GET /spaces/s1/projects": { projects: [WEB, OPS, OLD] } };
const agents = { "GET /spaces/s1/agents": { agents: [{ agent_id: "ag1" }] } };
const openWeb = (tasks: unknown[]) => ({ "GET /spaces/s1/tasks?project=p1": { tasks } });

beforeEach(() => {
  vi.clearAllMocks();
  run.agentId = "ag1";
});

describe("project.list", () => {
  it("lists the Space's live projects with their open and done counts", async () => {
    serve({ ...SPACES, ...projects });
    await expect(call(tool("project.list"), {})).resolves.toEqual({
      projects: [
        { key: "WEB", name: "Website", repository: "misty-org/web", open: 3, done: 2 },
        { key: "OPS", name: "Ops", open: 1, done: 0 },
      ],
    });
  });
});

describe("task.list", () => {
  it("lists open tasks, briefly, with who has them and their pull requests", async () => {
    serve({
      ...SPACES,
      ...projects,
      "GET /spaces/s1/tasks?": {
        tasks: [
          task("WEB-1", {
            assignee_agent_id: "ag1",
            subtask_count: 4,
            subtasks_done: 2,
            pull_requests: [{ number: 12, url: "u", title: "t", state: "open" }],
          }),
          task("OPS-1", { project_id: "p2", assignee_user_id: "u1" }),
        ],
      },
    });
    const result = (await call(tool("task.list"), {})) as { tasks: unknown[]; more: number };
    expect(result.more).toBe(0);
    expect(result.tasks).toEqual([
      expect.objectContaining({
        key: "WEB-1",
        project: "WEB",
        assignee: { agent_id: "ag1" },
        subtasks: "2/4",
        pull_requests: [{ number: 12, state: "open", url: "u" }],
      }),
      expect.objectContaining({ key: "OPS-1", project: "OPS", assignee: { user_id: "u1" } }),
    ]);
  });

  it("narrows to a project's closed tasks given to this agent", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      "GET /spaces/s1/tasks?project=p1&scope=closed": {
        tasks: [
          task("WEB-2", { status: "done", assignee_agent_id: "ag1" }),
          task("WEB-3", { status: "done", assignee_agent_id: "other" }),
          task("WEB-4", { status: "canceled", assignee_agent_id: "ag1" }),
        ],
      },
    });
    const result = (await call(tool("task.list"), {
      project: "website",
      status: "done",
      assignee: "me",
    })) as { tasks: { key: string }[] };
    expect(result.tasks.map((item) => item.key)).toEqual(["WEB-2"]);
    expect(calls.at(-1)?.path).toBe("/spaces/s1/tasks?project=p1&scope=closed");
  });

  it("finds the tasks nobody has", async () => {
    serve({
      ...SPACES,
      ...projects,
      "GET /spaces/s1/tasks?": {
        tasks: [task("WEB-1"), task("WEB-2", { assignee_user_id: "u1" })],
      },
    });
    const result = (await call(tool("task.list"), { assignee: "nobody" })) as {
      tasks: { key: string }[];
    };
    expect(result.tasks.map((item) => item.key)).toEqual(["WEB-1"]);
  });

  it("refuses a project the Space doesn't have", async () => {
    serve({ ...SPACES, ...projects });
    await expect(call(tool("task.list"), { project: "NOPE" })).rejects.toSatisfy((error) =>
      refusal(error).includes("no project with that key"),
    );
  });
});

describe("task.get", () => {
  it("reads a task by its key with its board column, fields, relations and recent comments", async () => {
    serve({
      ...SPACES,
      ...projects,
      ...openWeb([task("WEB-7")]),
      "GET /spaces/s1/tasks/id-WEB-7": {
        task: task("WEB-7", { description: "Do it", column_id: "col2", fields: { f1: "3" } }),
        subtasks: [task("WEB-8")],
        comments: [
          { author_agent_id: "ag1", body: "Started", created_at: "a" },
          { author_user_id: "u1", body: "Thanks", created_at: "b" },
        ],
        activity: [{ kind: "status", actor_github: "octo", data: {}, created_at: "c" }],
        relations: [
          {
            id: "r1",
            kind: "blocks",
            direction: "out",
            task: { id: "x", key: "WEB-9", title: "T", status: "todo" },
          },
          {
            id: "r2",
            kind: "blocks",
            direction: "in",
            task: { id: "y", key: "OPS-1", title: "U", status: "done" },
          },
        ],
        links: [{ id: "l", url: "https://x.test", title: "Spec" }],
        time_entries: [
          { started_at: "2026-11-30T10:00:00Z", ended_at: "2026-11-30T10:30:00Z", note: "" },
        ],
        ancestors: [{ key: "WEB-1", title: "Epic" }],
      },
      "GET /spaces/s1/project-setups": {
        setups: [
          {
            project_id: "p1",
            icon: "",
            columns: [
              { id: "col1", name: "Todo", kind: "todo" },
              { id: "col2", name: "Doing", kind: "in_progress" },
            ],
            fields: [
              {
                id: "f1",
                name: "Points",
                kind: "number",
                options: [],
                hidden_options: [],
                required: false,
                default_value: "",
              },
              {
                id: "f2",
                name: "Area",
                kind: "select",
                options: [],
                hidden_options: [],
                required: false,
                default_value: "",
              },
            ],
            rules: [],
          },
        ],
      },
    });
    const result = (await call(tool("task.get"), { task: "web-7" })) as Record<string, unknown>;
    expect(result.task).toMatchObject({ key: "WEB-7", description: "Do it", revision: 3 });
    expect(result.column).toBe("Doing");
    expect(result.fields).toEqual({ Points: "3", Area: null });
    expect(result.parents).toEqual(["WEB-1"]);
    expect(result.relations).toEqual([
      { kind: "blocks", task: "WEB-9", title: "T", status: "todo" },
      { kind: "blocked_by", task: "OPS-1", title: "U", status: "done" },
    ]);
    expect(result.comments).toEqual([
      { by: { agent_id: "ag1" }, text: "Started", at: "a" },
      { by: { user_id: "u1" }, text: "Thanks", at: "b" },
    ]);
    expect(result.activity).toEqual([
      { kind: "status", by: { github: "octo" }, data: {}, at: "c" },
    ]);
    expect(result.time_logged_minutes).toBe(30);
    expect(result.subtasks).toHaveLength(1);
  });

  it("looks through closed tasks page by page for a finished one", async () => {
    serve({
      ...SPACES,
      ...projects,
      ...openWeb([]),
      "GET /spaces/s1/tasks?scope=closed&project=p1": { tasks: [task("WEB-1")], next: "n1" },
      "GET /spaces/s1/tasks?scope=closed&project=p1&before=n1": {
        tasks: [task("WEB-2", { status: "done" })],
      },
      "GET /spaces/s1/tasks/id-WEB-2": {
        task: task("WEB-2", { status: "done" }),
        subtasks: [],
        comments: [],
        activity: [],
      },
      "GET /spaces/s1/project-setups": { setups: [] },
    });
    const result = (await call(tool("task.get"), { task: "WEB-2" })) as {
      task: { status: string };
      column: unknown;
    };
    expect(result.task.status).toBe("done");
    expect(result.column).toBeNull();
  });

  it("says there is no such task when the key isn't found or the id is refused", async () => {
    serve({
      ...SPACES,
      ...projects,
      ...openWeb([]),
      "GET /spaces/s1/tasks?scope=closed&project=p1": { tasks: [] },
      "GET /spaces/s1/tasks/not-a-key": refusedWith(404),
    });
    await expect(call(tool("task.get"), { task: "WEB-99" })).rejects.toSatisfy((error) =>
      refusal(error).startsWith("no task with that key"),
    );
    await expect(call(tool("task.get"), { task: "not-a-key" })).rejects.toSatisfy((error) =>
      refusal(error).startsWith("no task with that key"),
    );
  });
});

describe("task.create", () => {
  it("files a task as this agent, making labels it doesn't find and taking it on with 'me'", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      "GET /spaces/s1/task-labels": { labels: [{ id: "l1", name: "Bug" }] },
      "POST /spaces/s1/task-labels": { id: "l2", name: "Docs" },
      "POST /spaces/s1/tasks": task("WEB-10", { title: "Fix login" }),
    });
    await expect(
      call(tool("task.create"), {
        project: "WEB",
        title: "Fix login",
        priority: "high",
        due_on: "2026-12-05",
        labels: ["bug", "Docs"],
        assignee: "me",
        repeats: "weekly",
        repeat_on: ["Mon", "fri"],
      }),
    ).resolves.toEqual({ task: { key: "WEB-10", title: "Fix login", status: "todo" } });
    const body = calls.at(-1)!.body as Record<string, unknown>;
    expect(body).toMatchObject({
      project_id: "p1",
      title: "Fix login",
      priority: "high",
      due_on: "2026-12-05",
      label_ids: ["l1", "l2"],
      assignee_agent_id: "ag1",
      assignee_user_id: "",
      agent_thread_id: "th1",
      as_agent: "ag1",
      recurrence: expect.objectContaining({ frequency: "weekly", interval: 1, weekdays: [1, 5] }),
    });
    expect(
      calls.find((item) => item.method === "POST" && item.path.endsWith("task-labels"))?.body,
    ).toEqual({
      name: "Docs",
      tone: 0,
    });
  });

  it("refuses a due date that isn't a day, before writing anything", async () => {
    const calls = serve({ ...SPACES, ...projects, ...agents });
    await expect(
      call(tool("task.create"), { project: "WEB", title: "x", due_on: "Friday" }),
    ).rejects.toBeTruthy();
    expect(calls.some((item) => item.method === "POST")).toBe(false);
  });

  it("puts a task in a board column by its name and sets its fields", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      "GET /spaces/s1/project-setups": {
        setups: [
          {
            project_id: "p1",
            icon: "",
            columns: [{ id: "c9", name: "Review", kind: "in_review" }],
            fields: [
              {
                id: "f1",
                name: "Tags",
                kind: "multiselect",
                options: [],
                hidden_options: [],
                required: false,
                default_value: "",
              },
              {
                id: "f2",
                name: "Urgent",
                kind: "checkbox",
                options: [],
                hidden_options: [],
                required: false,
                default_value: "",
              },
            ],
            rules: [],
          },
        ],
      },
      "POST /spaces/s1/tasks": task("WEB-11"),
    });
    await call(tool("task.create"), {
      project: "WEB",
      title: "x",
      column: "review",
      fields: { tags: "a", Urgent: true },
    });
    expect(calls.at(-1)!.body).toMatchObject({
      column_id: "c9",
      fields: { f1: '["a"]', f2: "true" },
    });
  });

  it("refuses to give the task to 'me' from a run with no agent", async () => {
    run.agentId = "";
    serve({ ...SPACES, ...projects });
    await expect(
      call(tool("task.create"), { project: "WEB", title: "x", assignee: "me" }),
    ).rejects.toSatisfy((error) => refusal(error).includes("no agent to give the task to"));
  });
});

describe("task.update", () => {
  it("changes a task at the revision it was read at", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3")]),
      "PATCH /spaces/s1/tasks/id-WEB-3": task("WEB-3", { status: "in_review", priority: "low" }),
    });
    await expect(
      call(tool("task.update"), { task: "WEB-3", status: "in_review", assignee: "agent:ag2" }),
    ).resolves.toEqual({ task: { key: "WEB-3", status: "in_review", priority: "low" } });
    expect(calls.at(-1)!.body).toMatchObject({
      status: "in_review",
      assignee_agent_id: "ag2",
      revision: 3,
    });
  });

  it("refuses a change with nothing in it", async () => {
    serve({ ...SPACES, ...projects, ...agents, ...openWeb([task("WEB-3")]) });
    await expect(call(tool("task.update"), { task: "WEB-3" })).rejects.toBeTruthy();
  });

  it("says to read the task again when someone changed it at the same time", async () => {
    serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3")]),
      "PATCH /spaces/s1/tasks/id-WEB-3": refusedWith(409),
    });
    await expect(call(tool("task.update"), { task: "WEB-3", title: "New" })).rejects.toSatisfy(
      (error) => refusal(error).includes("read it again with task_get"),
    );
  });
});

describe("task.link_pr and task.comment", () => {
  it("links a GitHub pull request to a task in a project with a repository", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3")]),
      "POST /spaces/s1/tasks/id-WEB-3/pull-requests": task("WEB-3", { status: "in_review" }),
    });
    await expect(
      call(tool("task.link_pr"), {
        task: "WEB-3",
        url: "https://github.com/misty-org/web/pull/44",
      }),
    ).resolves.toEqual({ task: { key: "WEB-3", status: "in_review" } });
    expect(calls.at(-1)!.body).toEqual({
      url: "https://github.com/misty-org/web/pull/44",
      as_agent: "ag1",
    });
  });

  it("refuses an address that isn't a pull request, and a project with no repository", async () => {
    serve({
      ...SPACES,
      ...projects,
      "GET /spaces/s1/tasks?project=p2": { tasks: [task("OPS-1", { project_id: "p2" })] },
      ...openWeb([task("WEB-3")]),
    });
    await expect(
      call(tool("task.link_pr"), { task: "WEB-3", url: "https://gitlab.com/a/b/merge/1" }),
    ).rejects.toSatisfy((error) => refusal(error).includes("pull request's GitHub address"));
    await expect(
      call(tool("task.link_pr"), { task: "OPS-1", url: "https://github.com/a/b/pull/1" }),
    ).rejects.toSatisfy((error) => refusal(error).includes("has no GitHub repository"));
  });

  it("comments on a task as the agent", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3")]),
      "POST /spaces/s1/tasks/id-WEB-3/comments": {},
    });
    await expect(call(tool("task.comment"), { task: "WEB-3", message: "Done" })).resolves.toEqual({
      commented: "WEB-3",
    });
    expect(calls.at(-1)!.body).toEqual({ body: "Done", as_agent: "ag1" });
  });
});

describe("the rest of a task's tools", () => {
  it("describes a project's columns, visible field options and automations", async () => {
    serve({
      ...SPACES,
      ...projects,
      "GET /spaces/s1/project-setups": {
        setups: [
          {
            project_id: "p1",
            icon: "",
            columns: [{ id: "c1", name: "Shipped", kind: "done" }],
            fields: [
              {
                id: "f",
                name: "Size",
                kind: "select",
                options: ["S", "M", "XL"],
                hidden_options: ["XL"],
                required: true,
                default_value: "",
              },
            ],
            rules: [{ event: "pr_merged", column_id: "c1" }],
          },
        ],
      },
    });
    await expect(call(tool("project.get"), { project: "WEB" })).resolves.toEqual({
      project: { key: "WEB", name: "Website", repository: "misty-org/web" },
      columns: [{ name: "Shipped", state: "done" }],
      fields: [{ name: "Size", type: "select", options: ["S", "M"], required: true }],
      automations: [{ when: "pull request merged", move_to: "Shipped" }],
    });
  });

  it("links two tasks, and unlinks them", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3"), task("WEB-4")]),
      "POST /spaces/s1/tasks/id-WEB-3/relations": {},
      "GET /spaces/s1/tasks/id-WEB-3": {
        task: task("WEB-3"),
        subtasks: [],
        comments: [],
        activity: [],
        relations: [
          {
            id: "r1",
            kind: "blocks",
            direction: "out",
            task: { id: "id-WEB-4", key: "WEB-4", title: "", status: "" },
          },
        ],
      },
      "DELETE /spaces/s1/tasks/id-WEB-3/relations/r1": {},
    });
    await expect(
      call(tool("task.relate"), { task: "WEB-3", other: "WEB-4", kind: "blocks" }),
    ).resolves.toEqual({ linked: { task: "WEB-3", kind: "blocks", other: "WEB-4" } });
    await expect(
      call(tool("task.relate"), { task: "WEB-3", other: "WEB-4", remove: true }),
    ).resolves.toEqual({ unlinked: ["WEB-3", "WEB-4"] });
    expect(calls.at(-1)!.method).toBe("DELETE");
  });

  it("logs time, and says when a timer already runs", async () => {
    const calls = serve({
      ...SPACES,
      ...projects,
      ...openWeb([task("WEB-3")]),
      "POST /spaces/s1/tasks/id-WEB-3/time": () => (calls.length > 4 ? refusedWith(409) : {}),
    });
    await expect(
      call(tool("task.time"), { task: "WEB-3", action: "log", minutes: 45 }),
    ).resolves.toEqual({ task: "WEB-3", logged_minutes: 45 });
    const logged = calls.at(-1)!.body as { started_at: string; ended_at: string };
    expect(Date.parse(logged.ended_at) - Date.parse(logged.started_at)).toBe(45 * 60000);
    await expect(call(tool("task.time"), { task: "WEB-3", action: "start" })).rejects.toSatisfy(
      (error) => refusal(error) === "a timer is already running on this task",
    );
  });

  it("moves a task to another project and duplicates one", async () => {
    serve({
      ...SPACES,
      ...projects,
      ...agents,
      ...openWeb([task("WEB-3")]),
      "POST /spaces/s1/tasks/id-WEB-3/move": task("OPS-2"),
      "POST /spaces/s1/tasks/id-WEB-3/duplicate": task("WEB-12", { title: "Copy" }),
      "GET /spaces/s1/task-labels": { labels: [{ id: "l1", name: "Bug" }] },
      "POST /spaces/s1/tasks/id-WEB-3/links": {},
    });
    await expect(call(tool("task.move"), { task: "WEB-3", project: "OPS" })).resolves.toEqual({
      moved: { from: "WEB-3", to: "OPS-2" },
    });
    await expect(call(tool("task.duplicate"), { task: "WEB-3" })).resolves.toEqual({
      task: { key: "WEB-12", title: "Copy" },
    });
    await expect(call(tool("label.list"), {})).resolves.toEqual({ labels: ["Bug"] });
    await expect(
      call(tool("task.add_link"), { task: "WEB-3", url: "https://x.test", title: "Spec" }),
    ).resolves.toEqual({ task: "WEB-3", linked: "https://x.test" });
  });
});
