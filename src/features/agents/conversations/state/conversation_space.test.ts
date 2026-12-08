import { expect, it } from "vitest";
import { conversationInSpace, placeUnplacedChats } from "./conversation_space";

const home = { key: "home", spaceId: "home" };
const none = { key: "none", spaceId: null };

it("shows a chat only in its own Space", () => {
  expect(conversationInSpace({ spaceId: "home" }, home)).toBe(true);
  expect(conversationInSpace({ spaceId: "team" }, home)).toBe(false);
  expect(conversationInSpace({}, home)).toBe(false);
  expect(conversationInSpace({}, none)).toBe(false);
});

it("gives an agent chat with no Space its agent's Space, and drops it once the agent is gone", () => {
  const placed = { spaceId: "team", agentId: "a" };
  const old = { agentId: "a" };
  const orphan = { agentId: "gone" };
  const job = {};
  const next = placeUnplacedChats([placed, old, orphan, job], [{ id: "a", space_id: "home" }]);
  expect(next).toEqual([placed, { agentId: "a", spaceId: "home" }, job]);
  const settled = [placed, job];
  expect(placeUnplacedChats(settled, [])).toBe(settled);
});
