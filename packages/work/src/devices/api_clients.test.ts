import { describe, expect, it, vi } from "vitest";
import { createBotAutomationsApi } from "../bots/bot_automations_api";
import { createBotExchangesApi } from "../bots/bot_exchanges_api";
import { createBotJobsApi } from "../bots/bot_jobs_api";
import { createCalendarApi } from "../calendar/calendar_api";
import { createMemoryApi } from "../memory/memory_api";
import { createMemoryFilesApi } from "../memory/memory_files_api";
import { createPagesApi } from "../pages/pages_api";
import { createDeviceTrustApi } from "./device_trust_api";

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

describe("@misty/work M2-M14 API client factories", () => {
  it("device_trust_api routes confirmations, revocations, Stop all Bots, controls, recovery, and capabilities", async () => {
    const { calls, request } = makeRecorder();
    const api = createDeviceTrustApi(request);

    await api.listDevices();
    await api.listConfirmations();
    await api.confirmDevice("conf_1", { short_code: "123456", signed_note: "jwt" });
    await api.refuseDevice("conf_1");
    await api.revokeDevice("dev_2", { signed_note: "jwt_rev" });
    await api.removeDevice("dev_2", { signed_note: "jwt_rev" });
    await api.getBotControls();
    await api.stopAllBots();
    await api.listRecoveryRequests();
    await api.completeRecovery("rec_1");
    await api.cancelRecovery("rec_1");

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /me/devices",
      "GET /me/devices/confirmations",
      "POST /me/devices/confirmations/conf_1/confirm",
      "POST /me/devices/confirmations/conf_1/refuse",
      "POST /me/devices/dev_2/revoke",
      "DELETE /me/devices/dev_2",
      "GET /me/bot-controls",
      "POST /me/bot-controls/stop-all",
      "GET /me/recovery",
      "POST /me/recovery/rec_1/complete",
      "POST /me/recovery/rec_1/cancel",
    ]);
  });

  it("memory_api and memory_files_api route what the Memory page does", async () => {
    const { calls, request } = makeRecorder();
    const memory = createMemoryApi(request);
    const files = createMemoryFilesApi(request);

    expect((await memory.graph("sp_1")).facts).toEqual([]);
    await memory.fact("fact_1");
    await memory.updateFact("fact_1", { private: true });
    await memory.forget("facts", "fact_1");
    await memory.restore("events", "event_1");
    await memory.recall("launch", "sp_1");
    await memory.updateRefresh({ now: true });
    await memory.answerOffer("offer_1", true, "sp_1");
    await memory.setPlace("sp_1", "channel", "c_1", false);
    await files.list({ onlyDeparted: true, includeTeammates: false });
    await files.write({ space_id: "sp_1", path: "a.md", content: "hi" });
    await files.setPublic("mf_1", { is_public: true, expected_version: 1 });
    await files.move("mf_1", { target_path: "b.md", expected_version: 1 });
    await files.trash("mf_1", 2);
    await files.restore("mf_1");

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /spaces/sp_1/memory-graph",
      "GET /me/memory-facts/fact_1",
      "PATCH /me/memory-facts/fact_1",
      "DELETE /me/memory-facts/fact_1",
      "POST /me/memory-events/event_1/restore",
      "POST /me/memory-recall",
      "PATCH /me/memory-refresh",
      "POST /me/memory-offers/offer_1/answer",
      "PUT /spaces/sp_1/permission-documents",
      "GET /me/memory-files?include_teammates=false&only_departed=true",
      "PUT /me/memory-files",
      "PUT /me/memory-files/mf_1/public",
      "POST /me/memory-files/mf_1/move",
      "POST /me/memory-files/mf_1/trash",
      "POST /me/memory-files/mf_1/restore",
    ]);
    expect(calls[5]?.body).toEqual({ asked: "launch", limit: 20, space_ids: ["sp_1"] });
  });

  it("bot_jobs_api, bot_automations_api, bot_exchanges_api, calendar_api, and pages_api hit exact endpoints", async () => {
    const { calls, request } = makeRecorder();
    const jobs = createBotJobsApi(request);
    const automations = createBotAutomationsApi(request);
    const exchanges = createBotExchangesApi(request);
    const calendar = createCalendarApi(request);
    const pages = createPagesApi(request);

    await jobs.listJobs("b1", { state: "running" });
    await jobs.answerQuestion("q1", { decision: "allowed_once" });
    await jobs.getDailyUsage("b1", "2026-12-23");
    await jobs.listAuditLog("b1", { limit: 20 });
    await jobs.heartbeatQueueEntry("qm_1");
    await jobs.stopWaitingQueueEntry("qm_1");
    await jobs.moveQueueEntry("qm_1", { target_device_id: "dev_2", args: "{}", proof: "jwt" });

    await automations.approveScript("auto_1", { script_approval_sig: "sig" });
    await automations.runNow("auto_1");
    await automations.history("auto_1", 5);

    await exchanges.askBot({ from_bot_id: "b1", to_bot_id: "b2", question: "status?" });
    await exchanges.createGroup({ name: "Study", bot_ids: ["b1", "b2"] });
    await exchanges.sendGroupMessage("grp_1", { body: "Coordinate", target_bot_id: "b1" });

    await calendar.getSettings();
    await calendar.readRange({ from: "2026-12-21T00:00:00Z", to: "2026-12-28T00:00:00Z" });
    await calendar.acceptSuggestion("chg_1");
    await calendar.declineSuggestion("chg_2");
    await calendar.undoChange("chg_1");

    await pages.list({ botId: "b1" });
    await pages.addToLibrary("pg_1", { space_id: "sp_1", name: "report.md" });

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /me/bots/b1/jobs?state=running",
      "POST /me/bots/questions/q1/answer",
      "GET /me/bots/b1/usage?day=2026-12-23",
      "GET /me/bots/b1/audit-log?limit=20",
      "POST /me/queued-messages/qm_1/heartbeat",
      "POST /me/queued-messages/qm_1/stop-waiting",
      "POST /me/queued-messages/qm_1/move",
      "POST /me/automations/auto_1/approve-script",
      "POST /me/automations/auto_1/run-now",
      "GET /me/automations/auto_1/runs?limit=5",
      "POST /me/bots/exchanges/ask",
      "POST /me/bot-groups",
      "POST /me/bot-groups/grp_1/messages",
      "GET /me/calendar/settings",
      "GET /me/calendar/range?from=2026-12-21T00%3A00%3A00Z&to=2026-12-28T00%3A00%3A00Z",
      "POST /me/calendar/changes/chg_1/accept",
      "POST /me/calendar/changes/chg_2/decline",
      "POST /me/calendar/changes/chg_1/undo",
      "GET /me/pages?bot_id=b1",
      "POST /me/pages/pg_1/add-to-library",
    ]);
  });

  it("unwraps server envelopes and maps wire fields across calendar, device trust, bot jobs, automations, and pages", async () => {
    const calls: Array<{ method: string; path: string; body: unknown }> = [];
    const request = vi.fn(async (path: string, init?: { method?: string; body?: unknown }) => {
      const method = init?.method ?? "GET";
      const body = typeof init?.body === "string" ? JSON.parse(init.body) : undefined;
      calls.push({ method, path, body });
      if (path === "/me/calendar/events" && method === "POST") {
        return { event: { id: "cal_1", title: "Focus", revision: 1 }, applied: true };
      }
      if (path === "/me/calendar/events/cal_1" && method === "PATCH") {
        return {
          event: { id: "cal_1", title: "Deep work", revision: 2 },
          applied: false,
          suggested_change: { id: "chg_sug", state: "suggested" },
        };
      }
      if (path === "/me/devices/confirmations" && method === "POST") {
        return {
          confirmed: false,
          confirmation: { id: "dc_1", target_device_id: "dev_new", state: "pending" },
          short_code: "ABCD-1234",
        };
      }
      if (path === "/me/devices/confirmations/dc_1/confirm") {
        return {
          confirmation: { id: "dc_1", target_device_id: "dev_new", state: "confirmed" },
          device: { device_id: "dev_new" },
        };
      }
      if (path === "/me/devices/confirmations/dc_1/refuse") {
        return {
          confirmation: { id: "dc_1", target_device_id: "dev_new", state: "refused" },
        };
      }
      if (path === "/me/recovery" && method === "POST") {
        return { recovery: { id: "rec_1", state: "waiting" } };
      }
      if (path === "/me/recovery/rec_1/complete") {
        return { recovery: { id: "rec_1", state: "completed" }, device: { device_id: "dev_new" } };
      }
      if (path === "/me/recovery/rec_1/cancel") {
        return { recovery: { id: "rec_1", state: "canceled" } };
      }
      if (path === "/me/pages/pg_1/add-to-library") {
        return {
          page: { id: "pg_1", published_space_id: "sp_1" },
          artifact: { id: "art_42", space_id: "sp_1", name: "brief.md" },
        };
      }
      return {};
    });

    const calendar = createCalendarApi(request as never);
    const created = await calendar.createEvent({
      kind: "work_session",
      title: "Focus",
      recurrence: { freq: "weekly", interval: 1 },
    });
    expect(created).toMatchObject({ id: "cal_1", title: "Focus" });

    const updatedResult = await calendar.updateEventResult("cal_1", {
      title: "Deep work",
      revision: 1,
      recurrence: { freq: "daily", interval: 1 },
    });
    expect(updatedResult.event).toMatchObject({ id: "cal_1", revision: 2 });
    expect(updatedResult.applied).toBe(false);
    expect(updatedResult.suggested_change).toMatchObject({ id: "chg_sug" });

    await calendar.applyChange({
      note: "Reschedule",
      items: [
        {
          op: "update",
          event_id: "cal_1",
          title: "Deep work",
          revision: 2,
          recurrence: { freq: "weekly" },
        },
      ],
    });
    expect(calls[2]!.body).toEqual({
      note: "Reschedule",
      items: [
        {
          op: "update",
          id: "cal_1",
          title: "Deep work",
          expected_revision: 2,
          recurrence_json: { freq: "weekly" },
        },
      ],
    });

    const trust = createDeviceTrustApi(request as never);
    const createdConf = await trust.createConfirmation({
      target_device_id: "dev_new",
      target_name: "New Mac",
      target_platform: "macos",
      user_present_jkt: "jkt1",
      user_present_jwk: { kty: "EC" },
    });
    expect(createdConf).toMatchObject({ id: "dc_1", short_code: "ABCD-1234" });
    expect(
      await trust.confirmDevice("dc_1", { short_code: "ABCD1234", signed_note: "jwt" }),
    ).toMatchObject({
      id: "dc_1",
      state: "confirmed",
    });
    expect(await trust.refuseDevice("dc_1")).toMatchObject({ id: "dc_1", state: "refused" });
    await trust.revokeDevice("dev_2", { signed_note: "jwt_rev", password: "secret" });
    expect(calls.find((c) => c.path === "/me/devices/dev_2/revoke")?.body).toEqual({
      signed_note: "jwt_rev",
      password: "secret",
    });
    expect(
      await trust.startRecovery({
        backup_code: "CODE",
        device_id: "dev_new",
        name: "Mac",
        platform: "macos",
        user_present_jkt: "jkt",
        user_present_jwk: { kty: "EC" },
      }),
    ).toMatchObject({ id: "rec_1", state: "waiting" });
    expect(await trust.completeRecovery("rec_1")).toMatchObject({
      id: "rec_1",
      state: "completed",
    });
    expect(await trust.cancelRecovery("rec_1")).toMatchObject({ id: "rec_1", state: "canceled" });

    const jobs = createBotJobsApi(request as never);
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

    const automations = createBotAutomationsApi(request as never);
    await automations.save({
      bot_id: "b1",
      device_id: "d1",
      name: "Daily",
      cron_expr: "0 9 * * *",
      prompt: "Check",
    });
    expect(calls.find((c) => c.path === "/me/automations" && c.method === "POST")?.body).toEqual({
      bot_id: "b1",
      device_id: "d1",
      name: "Daily",
      cron_expr: "0 9 * * *",
      instructions: "Check",
    });
    await automations.save({
      id: "auto_1",
      bot_id: "b1",
      device_id: "d1",
      name: "Daily updated",
      cron_expr: "0 10 * * *",
      prompt: "Check again",
    });
    const patchAuto = calls.find((c) => c.path === "/me/automations/auto_1" && c.method === "PATCH")
      ?.body as Record<string, unknown>;
    expect(patchAuto).toEqual({
      device_id: "d1",
      name: "Daily updated",
      cron_expr: "0 10 * * *",
      instructions: "Check again",
    });
    expect("bot_id" in patchAuto).toBe(false);

    const pages = createPagesApi(request as never);
    const added = await pages.addToLibrary("pg_1", { space_id: "sp_1", name: "brief.md" });
    expect(added).toEqual({
      page: expect.objectContaining({ id: "pg_1", published_space_id: "sp_1", sources: [] }),
      artifact: { id: "art_42", space_id: "sp_1", name: "brief.md" },
      artifact_id: "art_42",
      space_id: "sp_1",
    });
  });
});
