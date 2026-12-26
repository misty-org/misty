import { describe, expect, it } from "vitest";
import { createDirectSpaceClients } from "./api_client.js";

interface CapturedRequest {
  method: string;
  url: string;
  headers: Headers;
  bodyText: string | null;
  json: unknown;
}

function createHarness(
  responder: (req: CapturedRequest) => Response | Promise<Response>,
  options: { server?: string; desktop?: boolean; spaceId?: string } = {},
) {
  const captured: CapturedRequest[] = [];
  const signed: string[] = [];
  const server = options.server ?? "https://example.org/proxy/v1";
  const desktop = options.desktop ?? false;
  const clients = createDirectSpaceClients({
    server,
    spaceId: options.spaceId ?? "team",
    ...(desktop ? {} : { token: async () => "test-token" }),
    headers: ({ method, url }) => {
      signed.push(`${method} ${url}`);
      return { "X-Misty-Device": "dev_1" };
    },
    fetch: async (input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      const method = init?.method ?? "GET";
      const headers = new Headers(init?.headers);
      let bodyText: string | null = null;
      if (typeof init?.body === "string") bodyText = init.body;
      let json: unknown = undefined;
      if (bodyText !== null) {
        try {
          json = JSON.parse(bodyText);
        } catch {
          json = undefined;
        }
      }
      const req: CapturedRequest = { method, url, headers, bodyText, json };
      captured.push(req);
      return responder(req);
    },
  });
  return { clients, captured, signed };
}

describe("api_client M1 fixes against Go handlers", () => {
  it("listTasks sends ?team=, ?project= and ?cycle=, wires cursor/limit, and returns real next_cursor", async () => {
    const { clients, captured } = createHarness(() =>
      Response.json({
        tasks: [
          { id: "t1", space_id: "team", team_id: "p1", title: "Alpha", status: "todo", assignee_user_id: "u1" },
          { id: "t2", space_id: "team", team_id: "p1", title: "Beta", status: "done", assignee_user_id: "u2" },
        ],
        next: "cur_next_42",
      }),
    );

    const page = await clients.teams.listTasks({
      teamId: "p1",
      projectId: "project_1",
      cycleId: "cycle_1",
      cursor: "cur_prev",
      limit: 25,
      status: "todo",
      assigneeUserId: "u1",
    });

    expect(captured).toHaveLength(1);
    const url = new URL(captured[0]!.url);
    expect(url.pathname).toBe("/proxy/v1/spaces/team/tasks");
    expect(url.searchParams.get("team")).toBe("p1");
    expect(url.searchParams.get("project")).toBe("project_1");
    expect(url.searchParams.get("cycle")).toBe("cycle_1");
    expect(url.searchParams.get("before")).toBe("cur_prev");
    expect(url.searchParams.get("limit")).toBe("25");
    expect(page.tasks).toHaveLength(1);
    expect(page.tasks[0]?.id).toBe("t1");
    expect(page.next_cursor).toBe("cur_next_42");
  });

  it("searchTasks reads hits from response (not tasks) and throws if hits is absent", async () => {
    const web = { task: { id: "t1", key: "WEB-1", title: "Fix login" }, excerpt: "login", where: "title" };
    const ops = { task: { id: "t2", key: "WEB2-1", title: "Login page" }, excerpt: "login", where: "title" };
    const { clients } = createHarness((req) =>
      req.url.endsWith("/teams")
        ? Response.json({ teams: [{ id: "p1", key: "WEB" }, { id: "p2", key: "WEB2" }] })
        : Response.json({ hits: [web, ops] }),
    );
    expect(await clients.teams.searchTasks("login")).toEqual([web, ops]);
    expect(await clients.teams.searchTasks("login", { teamId: "p1" })).toEqual([web]);
    await expect(clients.teams.searchTasks("login", { teamId: "p9" })).rejects.toMatchObject({
      code: "not_found",
    });

    const bad = createHarness(() => Response.json({ tasks: [{ id: "t1", title: "Wrong key" }] }));
    await expect(bad.clients.teams.searchTasks("login")).rejects.toMatchObject({
      code: "internal",
    });
  });

  it("createTask requires teamId and sends assignee_user_id and due_on; updateTask sends revision", async () => {
    const { clients, captured } = createHarness(() =>
      Response.json({ id: "t1", space_id: "team", team_id: "p1", title: "Ship" }),
    );

    await expect(
      clients.teams.createTask({ teamId: "  ", title: "Missing team" }),
    ).rejects.toMatchObject({ code: "invalid" });
    expect(captured).toHaveLength(0);

    await clients.teams.createTask({
      teamId: "p1",
      title: "Ship M1",
      assigneeUserId: "u_9",
      dueOn: "2026-12-30",
      columnId: "col_1",
      parentTaskId: "t_parent",
      projectId: "project_1",
      milestoneId: "ms_1",
      cycleId: "cycle_1",
      estimate: 3,
      requestId: "req_123",
    });
    expect(captured[0]!.method).toBe("POST");
    expect(captured[0]!.headers.get("Idempotency-Key")).toBe("req_123");
    expect(captured[0]!.json).toEqual({
      team_id: "p1",
      title: "Ship M1",
      assignee_user_id: "u_9",
      due_on: "2026-12-30",
      column_id: "col_1",
      parent_task_id: "t_parent",
      project_id: "project_1",
      milestone_id: "ms_1",
      cycle_id: "cycle_1",
      estimate: 3,
    });

    await clients.teams.updateTask("t1", {
      title: "Shipped",
      assigneeUserId: null,
      projectId: null,
      estimate: null,
      dueOn: "2026-12-31",
      archived: true,
      revision: 7,
    });
    expect(captured[1]!.method).toBe("PATCH");
    expect(captured[1]!.json).toEqual({
      title: "Shipped",
      assignee_user_id: "",
      project_id: "",
      estimate: null,
      due_on: "2026-12-31",
      archived: true,
      revision: 7,
    });
  });

  it("duplicateTask sends {} JSON body, addRelation sends task_id, the team update sends archived, labels send numeric tone", async () => {
    const { clients, captured } = createHarness(() => Response.json({ id: "ok" }));

    await clients.teams.duplicateTask("t1");
    expect(captured[0]!.method).toBe("POST");
    expect(captured[0]!.bodyText).toBe("{}");

    await clients.teams.addRelation("t1", { relatedTaskId: "t2", kind: "blocks" });
    expect(captured[1]!.json).toEqual({ task_id: "t2", kind: "blocks" });

    await clients.teams.update("p1", { name: "Renamed", archived: true, revision: 3 });
    expect(captured[2]!.json).toEqual({ name: "Renamed", archived: true, revision: 3 });

    await clients.teams.createLabel({ name: "Urgent", tone: 5 });
    expect(captured[3]!.json).toEqual({ name: "Urgent", tone: 5 });

    await clients.teams.updateLabel("l1", { tone: 2 });
    expect(captured[4]!.json).toEqual({ tone: 2 });
  });

  it("getSetup reads /team-setups and finds the team", async () => {
    const { clients, captured } = createHarness(() =>
      Response.json({
        setups: [
          { team_id: "p1", columns: [{ id: "c1", name: "Todo", kind: "todo" }], fields: [] },
        ],
      }),
    );

    const setup = await clients.teams.getSetup("p1");
    expect(captured[0]!.url).toBe("https://example.org/proxy/v1/spaces/team/team-setups");
    expect(setup.team_id).toBe("p1");
    await expect(clients.teams.getSetup("missing")).rejects.toMatchObject({ code: "not_found" });
  });

  it("reads projects and writes only what changes in one", async () => {
    const { clients, captured } = createHarness((req) =>
      req.method === "GET" && req.url.endsWith("/projects")
        ? Response.json({ projects: [{ id: "project_1", name: "Launch", team_ids: ["p1"] }] })
        : Response.json({ id: "project_1" }),
    );

    expect((await clients.projects.list())[0]?.team_ids).toEqual(["p1"]);
    await clients.projects.get("project/1");
    await clients.projects.create({ name: "Launch", teamIds: ["p1", "p2"], targetOn: "2027-02-01" });
    await clients.projects.update("project_1", { status: "completed", leadUserId: null, revision: 4 });
    await clients.projects.addUpdate("project_1", { health: "at_risk", body: "Waiting on copy" });

    const root = "https://example.org/proxy/v1/spaces/team/projects";
    expect(captured.map(({ method, url, json }) => [method, url, json])).toEqual([
      ["GET", root, undefined],
      ["GET", `${root}/project%2F1`, undefined],
      ["POST", root, { name: "Launch", team_ids: ["p1", "p2"], target_on: "2027-02-01" }],
      ["PATCH", `${root}/project_1`, { status: "completed", lead_user_id: "", revision: 4 }],
      ["POST", `${root}/project_1/updates`, { health: "at_risk", body: "Waiting on copy" }],
    ]);
  });

  it("createChannel/updateChannel send { title }, createSpace/updateSpace send { name }, createInvitation sends email or username only", async () => {
    const { clients, captured } = createHarness(() => Response.json({ id: "ok" }));

    await clients.spaces.createChannel({ title: "Design", kind: "text", categoryId: "cat_1" });
    expect(captured[0]!.json).toEqual({ title: "Design", kind: "text", category_id: "cat_1" });

    await clients.spaces.updateChannel("ch_1", { title: "Product Design" });
    expect(captured[1]!.json).toEqual({ title: "Product Design" });

    await clients.spaces.createSpace({ name: "Acme" });
    expect(captured[2]!.json).toEqual({ name: "Acme" });

    await clients.spaces.updateSpace({ name: "Acme Co" });
    expect(captured[3]!.json).toEqual({ name: "Acme Co" });

    await clients.spaces.createInvitation({ email: "alex@example.com" });
    expect(captured[4]!.json).toEqual({ email: "alex@example.com" });

    await clients.spaces.createInvitation({ username: "alex" });
    expect(captured[5]!.json).toEqual({ username: "alex" });
  });

  it("routes general channel reads, sends, edits, pins, reactions, and markRead to Space-level endpoints with content spans", async () => {
    const { clients, captured } = createHarness((req) => {
      if (req.url.includes("/conversations") && req.method === "GET") {
        return Response.json({ conversations: [{ id: "ch_2", space_id: "team", title: "Ops" }] });
      }
      if (req.url.includes("/replies")) {
        return Response.json({ messages: [{ id: "m2" }], has_older: true });
      }
      if (req.url.includes("/messages") && req.method === "GET") {
        return Response.json({ messages: [{ id: "m1" }], next_cursor: "seq_10" });
      }
      return Response.json({ id: "m1" });
    });

    const channels = await clients.spaces.channels();
    expect(channels.map((c) => c.id)).toEqual(["general", "ch_2"]);

    const readGen = await clients.spaces.readMessages("general", { before: 40, limit: 20 });
    expect(captured[1]!.url).toBe("https://example.org/proxy/v1/spaces/team/messages?before=40&limit=20");
    expect(readGen.next_cursor).toBe("seq_10");

    await clients.spaces.sendMessage("general", "Hello General", { replyToMessageId: "m0" });
    expect(captured[2]!.url).toBe("https://example.org/proxy/v1/spaces/team/messages");
    expect(captured[2]!.json).toEqual({
      content: [{ type: "text", text: "Hello General" }],
      reply_to_message_id: "m0",
    });

    await clients.spaces.editMessage("general", "m1", "Updated text");
    expect(captured[3]!.url).toBe("https://example.org/proxy/v1/spaces/team/messages/m1");
    expect(captured[3]!.json).toEqual({ content: [{ type: "text", text: "Updated text" }] });

    await clients.spaces.reactMessage("general", "m1", "thumbsup");
    expect(captured[4]!.url).toBe("https://example.org/proxy/v1/spaces/team/messages/m1/reactions/thumbsup");

    await clients.spaces.pinMessage("general", "m1");
    expect(captured[5]!.url).toBe("https://example.org/proxy/v1/spaces/team/messages/m1/pin");

    await clients.spaces.markRead("general", 99);
    expect(captured[6]!.url).toBe("https://example.org/proxy/v1/spaces/team/read");
    expect(captured[6]!.json).toEqual({ seq: 99 });

    const thread = await clients.spaces.readThread("m_root", { before: 12, limit: 15 });
    expect(captured[7]!.url).toBe(
      "https://example.org/proxy/v1/spaces/team/messages/m_root/replies?before=12&limit=15",
    );
    expect(thread.has_older).toBe(true);
    expect(thread.messages).toEqual([{ id: "m2" }]);

    await clients.spaces.sendMessage("ch_2", "Hello Ops");
    expect(captured[8]!.url).toBe(
      "https://example.org/proxy/v1/spaces/team/conversations/ch_2/messages",
    );
    expect(captured[8]!.json).toEqual({ content: [{ type: "text", text: "Hello Ops" }] });
  });

  it("uploads artifacts via two-step presigned reservation without FormData, agent_id, or thread_id", async () => {
    const { clients, captured } = createHarness((req) => {
      if (req.url.endsWith("/artifacts/uploads") && req.method === "POST") {
        return Response.json({
          upload_id: "up_1",
          single: {
            url: "https://storage.invalid/put/up_1",
            method: "PUT",
            headers: { "Content-Type": "application/octet-stream" },
          },
        });
      }
      if (req.url === "https://storage.invalid/put/up_1") {
        expect(req.headers.get("Authorization")).toBeNull();
        return new Response(null, { status: 200, headers: { ETag: '"etag1"' } });
      }
      if (req.url.endsWith("/artifacts/uploads/up_1/complete")) {
        return Response.json({ upload_id: "up_1" });
      }
      return Response.json({
        id: "art_1",
        space_id: "team",
        name: "notes.md",
        mime: "text/markdown",
        size: 5,
        current_version: 2,
        last_version: 2,
        version_count: 2,
      });
    });

    const bytes = new TextEncoder().encode("hello");
    await clients.artifacts.create({ name: "notes.md", mime: "text/markdown", bytes });

    expect(captured.map((r) => `${r.method} ${r.url}`)).toEqual([
      "POST https://example.org/proxy/v1/spaces/team/artifacts/uploads",
      "PUT https://storage.invalid/put/up_1",
      "POST https://example.org/proxy/v1/spaces/team/artifacts/uploads/up_1/complete",
      "POST https://example.org/proxy/v1/spaces/team/artifacts",
    ]);
    const createBody = captured[3]!.json as Record<string, unknown>;
    expect(createBody.upload_id).toBe("up_1");
    expect(createBody.name).toBe("notes.md");
    expect(createBody.mime).toBe("text/markdown");
    expect(String(createBody.id)).toMatch(/^art_[0-9a-f-]{36}$/);
    expect("agent_id" in createBody).toBe(false);
    expect("thread_id" in createBody).toBe(false);
    expect("project_id" in createBody).toBe(false);

    captured.length = 0;
    await clients.artifacts.saveVersion("art_1", bytes, { baseVersion: 2 });
    const versionCall = captured[captured.length - 1]!;
    expect(versionCall.method).toBe("POST");
    expect(versionCall.url).toBe("https://example.org/proxy/v1/spaces/team/artifacts/art_1/versions");
    expect(versionCall.json).toEqual({ upload_id: "up_1", version: 3 });
  });

  it("lists artifacts with cursor/limit and returns next_cursor; removes setVisibility", async () => {
    const { clients, captured } = createHarness(() =>
      Response.json({
        artifacts: [{ id: "art_1", space_id: "team", name: "a.md", mime: "text/markdown", size: 1, version_count: 1 }],
        next_cursor: "next_art_2",
      }),
    );

    const page = await clients.artifacts.list({ cursor: "c1", limit: 10 });
    expect(captured[0]!.url).toBe("https://example.org/proxy/v1/spaces/team/artifacts?cursor=c1&limit=10");
    expect(page.artifacts).toHaveLength(1);
    expect(page.next_cursor).toBe("next_art_2");
    expect("setVisibility" in clients.artifacts).toBe(false);
  });

  it("throws explicitly when server returns unexpected shape instead of returning []", async () => {
    const { clients } = createHarness(() => Response.json({ unexpected: true }));
    await expect(clients.teams.list()).rejects.toMatchObject({ code: "internal" });
    await expect(clients.projects.list()).rejects.toMatchObject({ code: "internal" });
    await expect(clients.artifacts.list()).rejects.toMatchObject({ code: "internal" });
    await expect(clients.memory.list()).rejects.toMatchObject({ code: "internal" });
  });
});

describe("api_client unified memory, calendar, pages, automations, and bots clients", () => {
  it("routes unified memory to /v1/me/memory-files", async () => {
    const { clients, captured } = createHarness((req) => {
      if (req.url.includes("/memory-files/search")) return Response.json({ hits: [] });
      if (req.url.includes("/memory-files") && req.method === "GET") return Response.json({ files: [] });
      return Response.json({ id: "mf_1", path: "notes.md", content: "hi", version: 1, is_public: false, origin: "you", space_id: "team", owner_user_id: "u1" });
    });

    await clients.memory.list({ spaceId: "team", prefix: "docs/", includeTeammates: true });
    await clients.memory.search({ query: "launch", spaceId: "team", limit: 10 });
    await clients.memory.write({ spaceId: "team", path: "notes.md", content: "hi", expectedVersion: 1, origin: "agent" });
    await clients.memory.move("mf_1", { targetSpaceId: "sp2", targetPath: "moved.md", expectedVersion: 1 });
    await clients.memory.trash("mf_1", 2);
    await clients.memory.restore("mf_1");
    await clients.memory.requestPublic("mf_1", { expectedVersion: 2, reason: "Share plan" });

    expect(captured.map((r) => `${r.method} ${new URL(r.url).pathname}${new URL(r.url).search}`)).toEqual([
      "GET /proxy/v1/me/memory-files?space_id=team&prefix=docs%2F&include_teammates=true",
      "GET /proxy/v1/me/memory-files/search?q=launch&space_id=team&limit=10",
      "PUT /proxy/v1/me/memory-files",
      "POST /proxy/v1/me/memory-files/mf_1/move",
      "POST /proxy/v1/me/memory-files/mf_1/trash",
      "POST /proxy/v1/me/memory-files/mf_1/restore",
      "POST /proxy/v1/me/memory-files/mf_1/request-public",
    ]);
    expect(captured[2]!.json).toEqual({
      space_id: "team",
      path: "notes.md",
      content: "hi",
      expected_version: 1,
      origin: "agent",
    });
  });

  it("routes calendar, pages, automations, and bots endpoints accurately", async () => {
    const { clients, captured } = createHarness((req) => {
      if (req.url.includes("/pages") && req.method === "GET") return Response.json({ pages: [] });
      if (req.url.includes("/automations") && req.url.includes("/runs")) return Response.json({ runs: [] });
      if (req.url.includes("/automations") && req.method === "GET") return Response.json({ automations: [] });
      if (req.url.endsWith("/me/bots") && req.method === "GET") return Response.json({ bots: [] });
      return Response.json({ ok: true });
    });

    await clients.calendar.read({ from: "2026-12-21T00:00:00Z", to: "2026-12-28T00:00:00Z", includeSuggestions: true });
    await clients.calendar.availability({ from: "2026-12-21T00:00:00Z", to: "2026-12-22T00:00:00Z", minMinutes: 30 });
    await clients.calendar.change({ note: "Plan essay", items: [{ title: "Draft" }], requestId: "req_cal" });
    await clients.calendar.undo("chg_1");

    await clients.pages.list({ botId: "b1", limit: 5 });
    await clients.pages.create({ title: "Brief", body: "# Hi", notChecked: ["pricing"] });
    await clients.pages.addToLibrary("pg_1", { spaceId: "team", name: "brief.md" });

    await clients.automations.list({ botId: "b1" });
    await clients.automations.save({ botId: "b1", deviceId: "dev_1", name: "Morning", cronExpr: "0 9 * * *" });
    await clients.automations.save({ automationId: "auto_1", botId: "b1", deviceId: "dev_1", name: "Morning 2", cronExpr: "0 10 * * *" });
    await clients.automations.setEnabled("auto_1", false);
    await clients.automations.runNow("auto_1");
    await clients.automations.history("auto_1", 10);

    await clients.bots.list();
    await clients.bots.ask({ toBotId: "b2", question: "Any updates?" });
    await clients.bots.delegate({ toBotId: "b2", prompt: "Summarize PRs", spaceIds: ["team"] });
    await clients.bots.jobHistory({ botId: "b2", jobId: "j1" });

    expect(captured.map((r) => `${r.method} ${new URL(r.url).pathname}`)).toEqual([
      "GET /proxy/v1/me/calendar/range",
      "GET /proxy/v1/me/calendar/availability",
      "POST /proxy/v1/me/calendar/changes",
      "POST /proxy/v1/me/calendar/changes/chg_1/undo",
      "GET /proxy/v1/me/pages",
      "POST /proxy/v1/me/pages",
      "POST /proxy/v1/me/pages/pg_1/add-to-library",
      "GET /proxy/v1/me/automations",
      "POST /proxy/v1/me/automations",
      "PATCH /proxy/v1/me/automations/auto_1",
      "POST /proxy/v1/me/automations/auto_1/enabled",
      "POST /proxy/v1/me/automations/auto_1/run-now",
      "GET /proxy/v1/me/automations/auto_1/runs",
      "GET /proxy/v1/me/bots",
      "POST /proxy/v1/me/bots/exchanges/ask",
      "POST /proxy/v1/me/bots/exchanges/delegate",
      "GET /proxy/v1/me/bots/b2/jobs/j1",
    ]);
    expect(captured[8]!.json).toEqual({
      bot_id: "b1",
      device_id: "dev_1",
      name: "Morning",
      cron_expr: "0 9 * * *",
    });
    expect(captured[9]!.json).toEqual({
      device_id: "dev_1",
      name: "Morning 2",
      cron_expr: "0 10 * * *",
    });
    expect("bot_id" in (captured[9]!.json as Record<string, unknown>)).toBe(false);
  });
});
