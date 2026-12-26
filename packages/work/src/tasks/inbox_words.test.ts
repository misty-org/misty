import { expect, it } from "vitest";
import { inboxLine, inboxShown, inboxSnoozed, inboxUnread, laterChoices } from "./inbox_words";
import type { InboxItem } from "./project_types";

const now = new Date("2026-12-26T12:00:00Z");
const item = (id: string, more: Partial<InboxItem> = {}) =>
  ({ id, kind: "assigned", data: {}, at: "2026-12-20T10:00:00Z", ...more }) as InboxItem;
const ids = (items: InboxItem[]) => items.map(({ id }) => id);

it("lists what woke up by when it did, and counts nothing that is put off", () => {
  const items = [
    item("old", { snoozed_until: "2026-12-26T09:00:00Z" }),
    item("new", { at: "2026-12-25T10:00:00Z" }),
    item("later", { snoozed_until: "2026-12-27T09:00:00Z" }),
    item("read", { read_at: "2026-12-21T10:00:00Z" }),
  ];
  expect(ids(inboxShown(items, now))).toEqual(["old", "new", "read"]);
  expect(ids(inboxSnoozed(items, now))).toEqual(["later"]);
  expect(inboxUnread(items, now)).toBe(2);
});

it("says what happened in one line", () => {
  expect(inboxLine(item("a"), "Sam")).toBe("Sam assigned this to you");
  expect(inboxLine(item("b", { kind: "comment", data: { body: "Ship it" } }), "Sam")).toBe(
    "Sam: Ship it",
  );
  expect(
    inboxLine(
      item("c", { kind: "project_update", data: { health: "at_risk", body: "Late" } }),
      "Sam",
    ),
  ).toBe("Sam said at risk: Late");
});

it("offers next week only when tomorrow isn't already Monday", () => {
  const labels = (day: string) => laterChoices(new Date(day)).map(({ label }) => label);
  expect(labels("2026-12-25T12:00:00")).toContain("Next week");
  expect(labels("2026-12-27T12:00:00")).not.toContain("Next week");
});
