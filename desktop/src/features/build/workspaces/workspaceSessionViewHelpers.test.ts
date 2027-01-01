import { expect, it } from "vitest";
import { readSavedSession } from "./workspaceSessionViewHelpers";

it("brings back a saved chat, and nothing that is not one", () => {
  const chat = { title: "Codex", target: "sess_1", provider: "codex" };
  expect(readSavedSession(chat)).toEqual(chat);
  expect(readSavedSession({ ...chat, target: "" })).toBeUndefined();
  expect(readSavedSession("sess_1")).toBeUndefined();
});
