import { expect, it } from "vitest";
import { readSavedSession } from "./workspaceSessionViewHelpers";

it("brings back a saved chat, but nothing that was saved as a terminal", () => {
  const chat = { title: "Codex", target: "sess_1", provider: "codex" };
  expect(readSavedSession(chat)).toEqual(chat);
  // As older versions wrote them.
  expect(readSavedSession({ ...chat, kind: "agent", mode: "chat" })).toEqual(chat);
  expect(readSavedSession({ ...chat, kind: "agent", mode: "terminal" })).toBeUndefined();
  expect(readSavedSession({ ...chat, kind: "terminal", mode: "terminal" })).toBeUndefined();
  // An agent in the person's own terminal never had a chat, so there is nothing to show.
  expect(readSavedSession({ ...chat, target: "mode-terminal-1", mode: "chat" })).toBeUndefined();
});
