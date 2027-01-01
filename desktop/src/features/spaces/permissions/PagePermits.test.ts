import { expect, it } from "vitest";
import { defaultRules, openRules } from "@misty/live/permissions/pageRules";
import { rulesInShort } from "./PagePermits";

it("says in a line what a page's rules come down to", () => {
  expect(rulesInShort("my_work", defaultRules.my_work)).toBe("Asks first: Push.");
  expect(rulesInShort("tasks", openRules("tasks"))).toBe("Everything is allowed.");
  expect(rulesInShort("calendar", { ...defaultRules.calendar, read: "no" })).toBe(
    "Asks first: Share outside. Never: Read.",
  );
});
