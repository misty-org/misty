import { expect, it } from "vitest";
import { validEvent } from "./account_event_model";

it("lets the account's security events through with what they name", () => {
  const event = {
    topic: "security.new_sign_in",
    session_id: "ses_1",
    name: "Studio Mac",
    platform: "macos",
  };
  expect(validEvent(event)).toBe(true);
  expect(validEvent({ topic: "security.session_revoked", session_id: "ses_2" })).toBe(true);
  expect(validEvent({ topic: "security.second_factor_changed" })).toBe(true);
});

it("refuses unknown topics and fields that aren't short text", () => {
  expect(validEvent({ topic: "security.anything" })).toBe(false);
  expect(validEvent({ topic: "security.new_sign_in", name: 7 })).toBe(false);
  expect(validEvent({ topic: "security.new_sign_in", name: "x".repeat(201) })).toBe(false);
});

it.each([
  "bot_conversations",
  "waiting",
  "bot_automation",
  "bot_exchange",
  "bot_group",
  "workspaces",
  "permissions",
])("lets %s through, which a page waits for", (topic) => {
  expect(validEvent({ topic, id: "x" })).toBe(true);
});
