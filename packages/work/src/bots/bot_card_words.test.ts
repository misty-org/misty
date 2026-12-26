import { describe, expect, it } from "vitest";
import type { BotCardSpec } from "./bot_card_types";
import { cardFolders, cardTeams, isRaisingBotPowers } from "./bot_card_words";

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
