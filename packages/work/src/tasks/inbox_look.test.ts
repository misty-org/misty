import { expect, it } from "vitest";
import { defaultInboxLook, inboxChoices, inboxListed, readInboxLook } from "./inbox_look";
import type { InboxItem } from "./project_types";

const now = new Date("2026-12-26T12:00:00Z");
const item = (id: string, day: number, more: Partial<InboxItem> = {}) =>
  ({ id, kind: "assigned", data: {}, at: `2026-12-${day}T10:00:00Z`, ...more }) as InboxItem;
const items = [
  item("read", 24, { read_at: "2026-12-24T11:00:00Z", actor_user_id: "sam" }),
  item("said", 23, { kind: "comment", actor_user_id: "kim" }),
  item("old", 21, { actor_user_id: "sam" }),
  item("later", 22, { kind: "comment", snoozed_until: "2026-12-28T09:00:00Z" }),
];
const nothing = () => undefined;
const ids = (look: object, open?: { id: string; wasUnread: boolean }) => {
  const listed = inboxListed(items, { ...defaultInboxLook, ...look }, nothing, open, now);
  return [listed.items.map(({ id }) => id), listed.snoozed.map(({ id }) => id)];
};

it("orders the inbox and leaves out what isn't asked for", () => {
  expect(ids({})).toEqual([["read", "said", "old"], ["later"]]);
  expect(ids({ oldestFirst: true, snoozed: false })).toEqual([["old", "said", "read"], []]);
  expect(ids({ unreadFirst: true })[0]).toEqual(["said", "old", "read"]);
  expect(ids({ read: false })[0]).toEqual(["said", "old"]);
  expect(ids({ only: { kind: ["comment"] } })).toEqual([["said"], ["later"]]);
  expect(ids({ only: { from: ["sam"], kind: ["comment"] } })).toEqual([[], []]);
});

it("keeps the open item in its place once it is read", () => {
  const open = { id: "read", wasUnread: true };
  expect(ids({ read: false }, open)[0]).toEqual(["read", "said", "old"]);
  expect(ids({ unreadFirst: true }, open)[0]).toEqual(["read", "said", "old"]);
  expect(ids({ unreadFirst: true }, { ...open, wasUnread: false })[0]).toEqual([
    "said",
    "old",
    "read",
  ]);
});

it("offers only what the inbox has, and what is picked already", () => {
  const from = {
    projectOf: nothing,
    nameOf: (id: string) => id.toUpperCase(),
    projectName: (id: string) => id,
  };
  const look = { ...defaultInboxLook, only: { from: ["ana"] } };
  expect(inboxChoices(items, "from", look, from).map(({ label }) => label)).toEqual([
    "ANA",
    "KIM",
    "SAM",
  ]);
  expect(inboxChoices(items, "kind", look, from).map(({ value }) => value)).toEqual([
    "assigned",
    "comment",
  ]);
  expect(inboxChoices(items, "project", look, from)).toEqual([]);
});

it("drops what it doesn't know of a kept look", () => {
  expect(
    readInboxLook({ read: false, snoozed: "no", mood: 1, only: { from: ["sam", 2], sky: ["x"] } }),
  ).toEqual({ read: false, only: { from: ["sam"] } });
});
