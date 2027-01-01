import { describe, expect, it, vi } from "vitest";
import { createBotExchangesApi } from "./botExchangesApi";
import { createBotJobsApi } from "./botJobsApi";

function makeRecorder() {
  const calls: Array<{ method: string; path: string; body: unknown }> = [];
  const request = vi.fn(async (path: string, init?: { method?: string; body?: unknown }) => {
    const method = init?.method ?? "GET";
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : undefined;
    calls.push({ method, path, body });
    return {};
  });
  return { calls, request: request as never };
}

describe("the Bot requests", () => {
  it("bot_jobs_api and bot_exchanges_api hit exact endpoints", async () => {
    const { calls, request } = makeRecorder();
    const jobs = createBotJobsApi(request);
    const exchanges = createBotExchangesApi(request);

    await jobs.listJobs("b1", { state: "running" });
    await jobs.answerQuestion("q1", { decision: "allowed_once" });
    await jobs.getDailyUsage("b1", "2026-12-23");
    await jobs.listAuditLog("b1", { limit: 20 });
    await jobs.heartbeatQueueEntry("qm_1");
    await jobs.stopWaitingQueueEntry("qm_1");
    await jobs.moveQueueEntry("qm_1", { target_device_id: "dev_2", args: "{}", proof: "jwt" });

    await exchanges.createGroup({ name: "Study", bot_ids: ["b1", "b2"] });
    await exchanges.sendGroupMessage("grp_1", { body: "Coordinate", target_bot_id: "b1" });

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /me/bots/b1/jobs?state=running",
      "POST /me/bots/questions/q1/answer",
      "GET /me/bots/b1/usage?day=2026-12-23",
      "GET /me/bots/b1/audit-log?limit=20",
      "POST /me/queued-messages/qm_1/heartbeat",
      "POST /me/queued-messages/qm_1/stop-waiting",
      "POST /me/queued-messages/qm_1/move",
      "POST /me/bot-groups",
      "POST /me/bot-groups/grp_1/messages",
    ]);
  });

  it("sends a job's fields under the names the server keeps them by", async () => {
    const { calls, request } = makeRecorder();
    const jobs = createBotJobsApi(request);
    await jobs.createJob("b1", {
      session_id: "s1",
      device_id: "d1",
      card_version: 1,
      title: "Run tests",
      plan: ["step 1"],
      done_when: [{ id: "dw1", label: "tests pass", done: false }],
    });
    expect(calls.find((c) => c.path === "/me/bots/b1/jobs" && c.method === "POST")?.body).toEqual({
      session_id: "s1",
      device_id: "d1",
      card_version: 1,
      title: "Run tests",
      plan_json: ["step 1"],
      done_when_json: [{ id: "dw1", label: "tests pass", done: false }],
    });
    await jobs.updateJob("b1", "j1", {
      state: "completed",
      plan: ["step 1"],
      done_when: [{ id: "dw1", label: "tests pass", done: true }],
      recorded_facts: [{ at: "2026-12-23T00:00:00Z", kind: "test", summary: "ok", passed: true }],
      report: {
        done: "Done",
        proof: [],
        skipped: [],
        needs_you: [],
        working_seconds: 10,
        cost_cents: 5,
      },
    });
    expect(
      calls.find((c) => c.path === "/me/bots/b1/jobs/j1" && c.method === "PATCH")?.body,
    ).toEqual({
      state: "completed",
      plan_json: ["step 1"],
      done_when_json: [{ id: "dw1", label: "tests pass", done: true }],
      recorded_facts_json: [
        { at: "2026-12-23T00:00:00Z", kind: "test", summary: "ok", passed: true },
      ],
      report_json: {
        done: "Done",
        proof: [],
        skipped: [],
        needs_you: [],
        working_seconds: 10,
        cost_cents: 5,
      },
    });
  });
});
