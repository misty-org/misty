import { expect, it, vi } from "vitest";

import type { BotRecord } from "./bot_identity";
import {
  listCardVersions,
  recordOfServerBot,
  restoreCardVersion,
  saveServerBot,
  type ServerBot,
} from "./bots_api";

const bot: BotRecord = {
  botId: "b1",
  account: "me",
  name: "Harbor",
  avatar: null,
  deviceId: "mini",
  deviceName: "Mac mini",
  locationOverride: null,
  provider: "claude",
  model: "claude-sonnet",
  instructions: "Check issues",
  sessionId: "s1",
  archived: false,
  createdAt: 1,
  updatedAt: 1,
};

it("saves a signed Bot card with default_device_id and retries on 409 conflict", async () => {
  let revision = 1;
  const saves: Array<Record<string, unknown>> = [];
  const request = vi.fn(async (_path: string, init?: { body?: unknown }) => {
    if (!init) return { bots: [{ id: "b1", revision }] };
    const body = JSON.parse(String(init.body)) as Record<string, unknown>;
    saves.push(body);
    if (saves.length === 1) {
      revision = 2;
      throw Object.assign(new Error("changed"), { status: 409 });
    }
    return body;
  });

  await saveServerBot(request as never, bot, {
    card_version: 3,
    card_signature: "sig_v3",
    signed_by_device_id: "dev_mac",
  });

  expect(saves.map((save) => save.expected_revision)).toEqual([1, 2]);
  expect(saves[0]?.default_device_id).toBe("mini");
  expect("home_device_id" in (saves[0] ?? {})).toBe(false);
  expect(saves[0]?.card_version).toBe(3);
  expect(saves[0]?.card_signature).toBe("sig_v3");
  expect(saves[0]?.signed_by_device_id).toBe("dev_mac");
});

it("keeps local folder overrides on the device and maps default_device_id cleanly", async () => {
  const bodies: string[] = [];
  const request = vi.fn(async (_path: string, init?: { body?: unknown }) => {
    if (init) bodies.push(String(init.body));
    return { bots: [] };
  });

  await saveServerBot(request as never, { ...bot, locationOverride: "/Users/me/shop" });
  expect(bodies.join()).not.toContain("/Users/me");

  const row = {
    id: "b1",
    default_device_id: "mbp",
    thread_id: "s1",
    name: "Harbor",
    provider: "claude",
    model: "",
    instructions: "",
    avatar: "",
  } as ServerBot;
  const known = { deviceId: "mini", deviceName: "Mac mini", locationOverride: "/Users/me/shop" };
  const mapped = recordOfServerBot(row, "me", known);
  expect(mapped.deviceId).toBe("mbp");
  expect(mapped.locationOverride).toBeNull();
});

it("lists and restores signed Bot card versions via server endpoints", async () => {
  const calls: Array<[string, string | undefined]> = [];
  const request = vi.fn(async (path: string, init?: { method?: string }) => {
    calls.push([path, init?.method]);
    if (path.endsWith("/card-versions")) {
      return { versions: [{ id: "cv_1", bot_id: "b1", card_version: 1 }] };
    }
    return { id: "b1", card_version: 4 };
  });

  const versions = await listCardVersions(request as never, "b1");
  expect(versions).toHaveLength(1);
  const restored = await restoreCardVersion(request as never, "b1", 1, {
    card_signature: "sig_restore",
    signed_by_device_id: "dev_mac",
  });
  expect(restored.card_version).toBe(4);
  expect(calls).toEqual([
    ["/me/bots/b1/card-versions", undefined],
    ["/me/bots/b1/card-versions/1/restore", "POST"],
  ]);
});
