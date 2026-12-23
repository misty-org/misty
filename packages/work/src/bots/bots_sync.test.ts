import { beforeEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  hostBotFolderSet: vi.fn(async () => undefined),
  hostBotScheduleDelete: vi.fn(async (_computer: string, _id: string) => undefined as unknown),
  hostBotScheduleUpsert: vi.fn(async (_computer: string, schedule: object) => ({
    schedule: { ...schedule, created_at_ms: 1, updated_at_ms: 1 },
  })),
  hostBotStateGet: vi.fn(async (): Promise<{ schedules: object[] }> => ({ schedules: [] })),
}));
vi.mock("../host/host_requests", () => host);

import type { BotRecord } from "./bot_identity";
import type { BotScheduleRecord } from "./bot_records";
import { recordOfServerBot, saveBot, type ServerBot } from "./bots_api";
import { endBotSchedules, refreshBotSchedules } from "./schedules";

const bot = {
  botId: "b1",
  name: "Harbor",
  deviceId: "mini",
  deviceName: "Mac mini",
  provider: "claude",
  model: "",
  instructions: "",
  sessionId: "s1",
  locationOverride: null,
} as unknown as BotRecord;
const schedule = (id: string, botHostDeviceId: string) =>
  ({
    id,
    name: id,
    prompt: "Check",
    cron: "0 9 * * *",
    enabled: true,
    botHostDeviceId,
  }) as BotScheduleRecord;

beforeEach(() => {
  vi.clearAllMocks();
  host.hostBotStateGet.mockResolvedValue({ schedules: [] });
  host.hostBotScheduleDelete.mockResolvedValue(undefined);
});

it("saves a Bot again when another device changed it in between", async () => {
  let revision = 1;
  const saves: { expected_revision: number }[] = [];
  const request = vi.fn(async (_path: string, init?: { body?: unknown }) => {
    if (!init) return { bots: [{ id: "b1", revision }] };
    const body = JSON.parse(String(init.body));
    saves.push(body);
    if (saves.length === 1) {
      revision = 2;
      throw Object.assign(new Error("changed"), { status: 409 });
    }
    return body;
  });
  await saveBot(request as never, bot);
  expect(saves.map((save) => save.expected_revision)).toEqual([1, 2]);
  expect(host.hostBotFolderSet).not.toHaveBeenCalled();
});

it("sends a Bot's folder to its computer and never to the server", async () => {
  const bodies: string[] = [];
  const request = vi.fn(async (_path: string, init?: { body?: unknown }) => {
    if (init) bodies.push(String(init.body));
    return { bots: [] };
  });
  await saveBot(request as never, { ...bot, locationOverride: "/Users/me/shop" });
  expect(host.hostBotFolderSet).toHaveBeenCalledWith("mini", "s1", "/Users/me/shop");
  expect(bodies.join()).not.toContain("/Users/me");
  const row = { id: "b1", home_device_id: "mbp", thread_id: "s1", name: "Harbor" } as ServerBot;
  const known = { deviceId: "mini", deviceName: "Mac mini", locationOverride: "/Users/me/shop" };
  expect(recordOfServerBot(row, "me", known).locationOverride).toBeNull();
});

it("takes schedules off the old computer before the new one gets them", async () => {
  const order: string[] = [];
  host.hostBotScheduleDelete.mockImplementation(async (computer) => order.push(`off ${computer}`));
  host.hostBotScheduleUpsert.mockImplementation(async (computer, saved) => {
    order.push(`on ${computer}`);
    return { schedule: { ...saved, created_at_ms: 1, updated_at_ms: 1 } };
  });
  await refreshBotSchedules(bot, [schedule("nightly", "mbp"), schedule("here", "mini")]);
  expect(order).toEqual(["off mbp", "on mini"]);
  host.hostBotScheduleDelete.mockRejectedValue(new Error("offline"));
  host.hostBotScheduleUpsert.mockClear();
  await expect(refreshBotSchedules(bot, [schedule("nightly", "mbp")])).rejects.toThrow(
    "still scheduled on this Bot's old computer",
  );
  expect(host.hostBotScheduleUpsert).not.toHaveBeenCalled();
});

it("won't delete a Bot that a sleeping computer would still start", async () => {
  host.hostBotStateGet.mockRejectedValue(new Error("offline"));
  await expect(endBotSchedules(bot, [schedule("nightly", "mini")])).rejects.toThrow("Mac mini");
  await expect(endBotSchedules(bot, [])).resolves.toBeUndefined();
  host.hostBotStateGet.mockResolvedValue({ schedules: [{ id: "nightly" }] });
  await endBotSchedules(bot, []);
  expect(host.hostBotScheduleDelete).toHaveBeenCalledWith("mini", "nightly");
});
