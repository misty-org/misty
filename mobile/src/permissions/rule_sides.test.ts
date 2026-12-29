import { expect, it } from "vitest";
import { ruleSides } from "./rule_sides";

const space = { id: "sp_1", name: "Acme" };
const shown = (sides: ReturnType<typeof ruleSides>) => sides.map(({ label, page, spaceId }) => [label, page, spaceId]);

it("has a Space's rules and the person's own stricter ones on a Space's page", () => {
  expect(shown(ruleSides("tasks", space))).toEqual([["Acme", "tasks", "sp_1"], ["Only mine", "tasks", ""]]);
});

it("has the shared workspaces' rules beside the person's own in Work", () => {
  expect(shown(ruleSides("my_work", space))).toEqual([["Mine", "my_work", ""], ["Shared", "work", "sp_1"], ["Shared, only mine", "work", ""]]);
});

it("has only the person's own on a page of theirs", () => {
  expect(shown(ruleSides("calendar", space))).toEqual([["Mine", "calendar", ""]]);
});
