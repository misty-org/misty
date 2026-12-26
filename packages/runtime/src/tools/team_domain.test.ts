import { describe, expect, it } from "vitest";
import { createDirectSpaceClients } from "../api_client.js";
import { createMistyToolRouter, type MistyToolContext } from "./domains.js";

function harness() {
  const sent: unknown[] = [];
  const clients = createDirectSpaceClients({
    server: "https://example.org",
    spaceId: "sp_1",
    fetch: async (input, init) => {
      const path = String(input).replace("https://example.org/v1/spaces/sp_1", "");
      sent.push([
        init?.method ?? "GET",
        path,
        init?.body ? JSON.parse(String(init.body)) : undefined,
      ]);
      return Response.json(path === "/projects" && !init?.body ? { projects: [] } : { id: "ok" });
    },
  });
  const router = createMistyToolRouter();
  const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Claude" }, clients };
  return {
    sent,
    call: (action: string, input: Record<string, unknown>) =>
      router.call("teams", { action, spaceId: "sp_1", ...input }, ctx),
  };
}

describe("teams tools", () => {
  it("makes, changes and reports on a project", async () => {
    const { sent, call } = harness();
    await call("project_list", {});
    await call("project_get", { projectId: "project_1" });
    await call("project_create", { name: "Launch", teamIds: ["t1", "t2"], status: "planned" });
    await call("project_update", { projectId: "project_1", targetOn: null, summary: "" });
    await call("project_update_add", { projectId: "project_1", health: "on_track", body: "Good" });
    expect(sent).toEqual([
      ["GET", "/projects", undefined],
      ["GET", "/projects/project_1", undefined],
      ["POST", "/projects", { name: "Launch", team_ids: ["t1", "t2"], status: "planned" }],
      ["PATCH", "/projects/project_1", { target_on: "", summary: "" }],
      ["POST", "/projects/project_1/updates", { health: "on_track", body: "Good" }],
    ]);
  });

  it("puts a task in a team, and in a project and a cycle when asked", async () => {
    const { sent, call } = harness();
    await call("task_create", {
      teamId: "t1",
      title: "Ship",
      status: "triage",
      projectId: "project_1",
      cycleId: "cycle_1",
      estimate: 5,
    });
    await call("task_update", { taskId: "task_1", cycleId: null, milestoneId: "ms_1" });
    expect(sent).toEqual([
      [
        "POST",
        "/tasks",
        {
          team_id: "t1",
          title: "Ship",
          status: "triage",
          project_id: "project_1",
          cycle_id: "cycle_1",
          estimate: 5,
        },
      ],
      ["PATCH", "/tasks/task_1", { milestone_id: "ms_1", cycle_id: "" }],
    ]);
  });

  it("refuses words the server has no place for", async () => {
    const { sent, call } = harness();
    for (const [action, input] of [
      ["project_update", { projectId: "project_1", status: "done" }],
      ["project_update_add", { projectId: "project_1", health: "fine", body: "x" }],
      ["task_create", { teamId: "t1", title: "x", status: "open" }],
      ["task_relation_add", { taskId: "a", relatedTaskId: "b", kind: "copies" }],
      ["task_create", { projectId: "project_1", title: "No team" }],
    ] as const) {
      expect((await call(action, input)).isError, action).toBe(true);
    }
    expect(sent).toEqual([]);
  });
});
