import { startingBotCard } from "@misty/work/bots/bot_card_words";
import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { expect, it, vi } from "vitest";

vi.mock("@/model/bot_store", () => ({ useBots: { getState: () => ({}) } }));

import { before } from "./bot_changes";

const bot = { name: "Scout", avatar: "owl", card: { ...startingBotCard, job: "Read the news", provider: "claude" } } as SignedBotRecord;

it("keeps only what a change replaces, for Undo", () => {
  expect(before(bot, { card: { job: "Read the mail" } })).toEqual({ card: { job: "Read the news" } });
  expect(before(bot, { name: "Pip", avatar: "cat" })).toEqual({ name: "Scout", avatar: "owl" });
});

it("takes a way of talking away again that wasn't there", () => {
  expect(before(bot, { card: { manner: "Short" } })).toEqual({ card: { manner: undefined } });
});
