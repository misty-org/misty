import { expect, it } from "vitest";
import { claimedWork } from "./claimed_work";

const said = (text: string, over: object = {}) =>
  claimedWork({ sender_kind: "person", content: [{ type: "text", text }], ...over });

it("reads what someone says they have started on", () => {
  expect(said("Working on: the  login\npage")).toBe("the login page");
  expect(said("  WORKING ON: tests")).toBe("tests");
});

it("leaves every other message as it was written", () => {
  expect(said("Working on:")).toBeUndefined();
  expect(said("I was working on: tests")).toBeUndefined();
  expect(said("Handoff:\nfinish the docs")).toBeUndefined();
  expect(said("Working on: tests", { sender_kind: "agent" })).toBeUndefined();
});
