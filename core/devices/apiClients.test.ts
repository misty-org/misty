import { describe, expect, it, vi } from "vitest";
import { createCalendarApi } from "@misty/core/calendar/calendarApi";
import { createDeviceTrustApi } from "./deviceTrustApi";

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

describe("the device and calendar requests", () => {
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

  it("calendar_api hits exact endpoints", async () => {
    const { calls, request } = makeRecorder();
    const calendar = createCalendarApi(request);

    await calendar.getSettings();
    await calendar.readRange({ from: "2026-12-21T00:00:00Z", to: "2026-12-28T00:00:00Z" });
    await calendar.acceptSuggestion("chg_1");
    await calendar.declineSuggestion("chg_2");
    await calendar.undoChange("chg_1");

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /me/calendar/settings",
      "GET /me/calendar/range?from=2026-12-21T00%3A00%3A00Z&to=2026-12-28T00%3A00%3A00Z",
      "POST /me/calendar/changes/chg_1/accept",
      "POST /me/calendar/changes/chg_2/decline",
      "POST /me/calendar/changes/chg_1/undo",
    ]);
  });

  it("unwraps server envelopes and maps wire fields across calendar and device trust", async () => {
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

    const trust = createDeviceTrustApi(request as never);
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
  });
});
