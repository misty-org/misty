import { describe, expect, it } from "vitest";
import type { BotCardSpec } from "./botCardTypes";
import { cardFolders, cardTeams, isRaisingBotPowers, startingBotCard } from "./botCardWords";

const card = (allowed_projects: string[]) =>
  ({
    allowed_projects,
    allowed_spaces: ["space_1"],
    allowed_network_hosts: [],
    approved_actions: [],
    sites: [],
    permission_mode: "ask",
    daily_minutes_limit: 60,
    daily_usd_limit_cents: 0,
  }) as unknown as BotCardSpec;

describe("what a card's one list holds", () => {
  const reach = ["/work/shop", "C:\\work", "ssh:box", "team_web"];
  it("tells folders from teams", () => {
    expect(cardFolders(reach)).toEqual(["/work/shop", "C:\\work", "ssh:box"]);
    expect(cardTeams(reach)).toEqual(["team_web"]);
  });

  it("counts taking the last team off as more power, since none means every team", () => {
    const before = card(["/work/shop", "team_web", "team_ops"]);
    expect(isRaisingBotPowers(before, card(["/work/shop", "team_web"]))).toBe(false);
    expect(isRaisingBotPowers(before, card(["team_web"]))).toBe(false);
    expect(isRaisingBotPowers(before, card(["/work/shop"]))).toBe(true);
    expect(isRaisingBotPowers(before, card([]))).toBe(true);
    expect(isRaisingBotPowers(card(["/work/shop"]), card([]))).toBe(false);
  });
});

describe("what counts as more power", () => {
  const raises = (more: Partial<BotCardSpec>, before: Partial<BotCardSpec> = {}) =>
    isRaisingBotPowers(
      { ...startingBotCard, ...before },
      { ...startingBotCard, ...before, ...more },
    );

  it("leaves words, engine and anything taken away to Undo", () => {
    expect(raises({ job: "New job", manner: "Brief", provider: "codex", model: "x" })).toBe(false);
    expect(raises({ daily_minutes_limit: 15 })).toBe(false);
    expect(raises({ sites: [] }, { sites: [{ origin: "https://a.example" } as never] })).toBe(
      false,
    );
  });

  it("asks for Touch ID before anything is added", () => {
    expect(raises({ command_line_enabled: true })).toBe(true);
    expect(raises({ permission_mode: "bypass" }, { permission_mode: "ask" })).toBe(true);
    expect(raises({ daily_minutes_limit: 61 })).toBe(true);
    expect(raises({ allowed_projects: ["/shop"] })).toBe(true);
    expect(raises({ default_device_id: "other" }, { default_device_id: "mini" })).toBe(true);
  });

  it("asks for Touch ID when the Bot's own computer goes on, and when it goes off", () => {
    expect(raises({ own_computer: true })).toBe(true);
    expect(raises({ own_computer: false }, { own_computer: true })).toBe(true);
    expect(raises({ own_computer: false })).toBe(false);
    expect(raises({ job: "New job" }, { own_computer: true })).toBe(false);
  });

  it("counts taking the working time limit away as the most a Bot can get", () => {
    expect(raises({ daily_minutes_limit: 0 })).toBe(true);
    expect(raises({ daily_minutes_limit: 0 }, { daily_minutes_limit: 60 })).toBe(true);
    expect(raises({ daily_minutes_limit: 60 }, { daily_minutes_limit: 0 })).toBe(false);
    expect(raises({ daily_minutes_limit: 0 }, { daily_minutes_limit: 0 })).toBe(false);
  });

  it("counts taking the spending limit away as the most a Bot can get", () => {
    expect(raises({ daily_usd_limit_cents: 0 })).toBe(true);
    expect(raises({ daily_usd_limit_cents: 900 }, { daily_usd_limit_cents: 0 })).toBe(false);
  });

  it("counts opening a card to every Space, and not narrowing it", () => {
    expect(raises({ allowed_spaces: [] }, { allowed_spaces: ["s1"] })).toBe(true);
    expect(raises({ allowed_spaces: ["s1"] })).toBe(false);
  });
});
