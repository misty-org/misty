import { describe, expect, it } from "vitest";
import { whereToRun } from "./run_on_device";

const mini = { id: "mini", name: "Mac mini", online: true };
const book = { id: "book", name: "MacBook", online: true };
const tower = { id: "tower", name: "Tower", online: false };
const remoteOff = { id: "studio", name: "Studio", online: true, remoteControl: false };
const shop = { id: "shop", computerId: "book" };
const infra = { id: "infra", computerId: "tower" };

describe("whereToRun (zero silent fallbacks)", () => {
  it("asks the owner to choose a device when none was picked, never auto-picking first awake", () => {
    expect(whereToRun([tower, mini, book], [infra, shop], {})).toEqual({
      kind: "choose_device",
      reason: "Choose which computer should run this work.",
    });
  });

  it("reports unavailable when no devices exist or none are reachable", () => {
    expect(whereToRun([], [shop], {})).toEqual({
      kind: "unavailable",
      reason: "No computers are connected to this account.",
    });
    expect(whereToRun([tower, remoteOff], [infra], {})).toEqual({
      kind: "unavailable",
      reason: "No reachable computers are online right now.",
    });
  });

  it("never falls back to another computer when the chosen device is offline or remote control is off", () => {
    expect(whereToRun([mini, book, tower], [shop, infra], { device: "tower" })).toEqual({
      kind: "unavailable",
      reason: "Tower is asleep or offline. Pick another device or wake it.",
    });
    expect(whereToRun([mini, remoteOff], [shop], { device: "studio" })).toEqual({
      kind: "unavailable",
      reason: "Studio is asleep or offline. Pick another device or wake it.",
    });
  });

  it("never falls back to another workspace when the picked workspace is on a different device", () => {
    expect(whereToRun([mini, book], [shop], { device: "mini", workspace: "shop" })).toEqual({
      kind: "unavailable",
      reason: "This workspace isn't on Mac mini.",
    });
  });

  it("returns ready only when the chosen device is online and the workspace (if any) lives on it", () => {
    expect(whereToRun([mini, book], [shop], { device: "book", workspace: "shop" })).toEqual({
      kind: "ready",
      deviceId: "book",
      workspaceId: "shop",
    });
    expect(whereToRun([mini, book], [], { device: "mini" })).toEqual({
      kind: "ready",
      deviceId: "mini",
    });
  });
});
