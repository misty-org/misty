import { describe, expect, it } from "vitest";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import { isRaisingBotPowers } from "./botCardWords";
import { computersForBots, engineOn, firstBotCard, setupSteps, suggestBotNames } from "./botSetup";

const computer = (device_id: string, more: Partial<TrustedDeviceRecord> = {}, signedIn = true) =>
  ({
    device_id,
    platform: "macos",
    confirmed_at: "2026-12-01T00:00:00Z",
    revoked_at: null,
    main: false,
    capabilities: { providers: { claude: { installed: true, signed_in: signedIn } } },
    ...more,
  }) as unknown as TrustedDeviceRecord;

describe("naming a new Bot", () => {
  it("starts with a name that fits the job", () => {
    const names = suggestBotNames("Fix failing tests", []);
    expect(names[0]).toBe("Patch");
    expect(new Set(names).size).toBe(3);
  });

  it("never suggests a name another Bot has", () => {
    expect(suggestBotNames("Fix failing tests", ["patch "])).not.toContain("Patch");
  });

  it("suggests the same names for the same job", () => {
    expect(suggestBotNames("Water plants", [])).toEqual(suggestBotNames("Water plants", []));
  });
});

describe("where a Bot can live", () => {
  it("offers confirmed computers that are signed in to an agent, the main one first", () => {
    const all = [
      computer("other"),
      computer("this"),
      computer("main", { main: true }),
      computer("phone", { platform: "ios" }),
      computer("new", { confirmed_at: null }),
      computer("gone", { revoked_at: "2026-12-02T00:00:00Z" }),
      computer("signed-out", {}, false),
    ];
    expect(computersForBots(all, "this").map((item) => item.device_id)).toEqual([
      "main",
      "this",
      "other",
    ]);
    expect(engineOn(all[0]!)).toBe("claude");
    expect(engineOn(all[6]!)).toBeUndefined();
  });

  it("asks which computer only when there is a choice", () => {
    expect(setupSteps(1)).toHaveLength(3);
    expect(setupSteps(2)).toEqual(["job", "name", "manner", "computer"]);
  });
});

it("starts a Bot with a card that needs no Touch ID", () => {
  const card = firstBotCard({ job: " Watch prices ", manner: "", device_id: "main" }, "claude");
  expect(card).toMatchObject({
    job: "Watch prices",
    provider: "claude",
    default_device_id: "main",
    permission_mode: "bypass",
    command_line_enabled: false,
    open_web_enabled: false,
    allowed_projects: [],
    sites: [],
  });
  expect(card).not.toHaveProperty("manner");
  expect(isRaisingBotPowers(null, card)).toBe(false);
});
