import { expect, it, vi } from "vitest";
import { accessEntries, sameOverwrites, withPrivate } from "./channel_access";
import { expiresLine, inviteTyped } from "./invitations";
import type { SpaceMember } from "./member_types";
import { rolePatch } from "./role_draft";
import type { SpacePermission, SpaceRoleDef } from "./role_types";
import { allowedModes, channelProblem } from "./save_channel";
import { channelReaders, memberLine, movedRole, roleRights, spaceCan } from "./space_rights";
import type { Space } from "./space_types";

const role = (id: string, position: number, permissions: SpacePermission[] = []): SpaceRoleDef => ({
  id,
  space_id: "s",
  name: id,
  color: "",
  position,
  hoist: false,
  mentionable: false,
  permissions,
  is_default: id === "everyone",
  created_at: "",
  updated_at: "",
});
const person = (user_id: string, role_ids: string[] = [], owner = false) =>
  ({ user_id, role_ids, role: owner ? "owner" : "member" }) as SpaceMember;
const space = (role: "owner" | "member", permissions?: SpacePermission[]) =>
  ({ id: "s", role, permissions }) as Space;

const everyone = role("everyone", 0, ["messages.read"]);
const helper = role("helper", 1);
const lead = role("lead", 2, ["roles.manage"]);
const roles = [everyone, helper, lead];

it("lets people change only roles below their own highest", () => {
  const rights = roleRights(space("member", ["roles.manage"]), roles, ["lead"]);
  expect(rights.custom.map((item) => item.id)).toEqual(["helper", "lead"]);
  expect([everyone, helper, lead].map(rights.editable)).toEqual([true, true, false]);
  const owner = roleRights(space("owner"), roles, []);
  expect(roles.every(owner.editable)).toBe(true);
  const reader = roleRights(space("member", ["messages.read"]), roles, ["lead"]);
  expect(roles.some(reader.editable)).toBe(false);
});

it("grants owners full Space permissions and falls back to member defaults", () => {
  expect(spaceCan(space("owner"), "space.invite")).toBe(true);
  expect(spaceCan(space("member"), "space.invite")).toBe(false);
  expect(spaceCan(space("member"), "messages.write")).toBe(true);
  expect(spaceCan(undefined, "messages.read")).toBe(false);
});

it("counts what a channel says of a person over their roles, and roles over everyone", () => {
  const people = [
    person("owner", [], true),
    person("ana"),
    person("ben", ["helper"]),
    person("cam", ["helper"]),
  ];
  const readers = (overwrites: Parameters<typeof channelReaders>[0]["overwrites"]) =>
    channelReaders({ overwrites }, people, roles).map((item) => item.user_id);
  const read: SpacePermission[] = ["messages.read"];
  const closed = { role_id: "everyone", allow: [], deny: read };
  expect(readers([])).toEqual(["owner", "ana", "ben", "cam"]);
  expect(readers([closed])).toEqual(["owner"]);
  expect(readers([closed, { role_id: "helper", allow: read, deny: [] }])).toEqual([
    "owner",
    "ben",
    "cam",
  ]);
  expect(
    readers([
      closed,
      { role_id: "helper", allow: read, deny: [] },
      { user_id: "cam", allow: [], deny: read },
    ]),
  ).toEqual(["owner", "ben"]);
});

it("moves a role one place and stops at both ends", () => {
  expect(movedRole([helper, lead], "lead", -1)).toEqual(["lead", "helper"]);
  expect(movedRole([helper, lead], "lead", 1)).toBeUndefined();
  expect(movedRole([helper, lead], "gone", 1)).toBeUndefined();
});

it("says what someone is, highest role first", () => {
  expect(memberLine(person("ana", ["helper", "lead"]), roles, false)).toBe("lead, helper");
  expect(memberLine(person("ana"), roles, true)).toBe("Member, you");
  expect(memberLine(person("ana", [], true), roles, false)).toBe("Owner");
});

it("saves only what changed about a role, and only permissions of everyone's", () => {
  const same = { name: " helper ", color: "", permissions: [] };
  expect(rolePatch(helper, same)).toEqual({});
  expect(rolePatch(helper, { ...same, name: "Guide", permissions: ["messages.pin"] })).toEqual({
    name: "Guide",
    permissions: ["messages.pin"],
  });
  expect(rolePatch(everyone, { name: "All", permissions: ["messages.read"] })).toEqual({});
});

it("closes a channel to everyone and keeps the person who closed it in", () => {
  const closed = withPrivate([], "everyone", true, "ana");
  expect(accessEntries(closed, "everyone", ["helper"], [{ kind: "role", id: "helper" }])).toEqual([
    { kind: "role", id: "everyone" },
    { kind: "person", id: "ana" },
    { kind: "role", id: "helper" },
  ]);
  expect(sameOverwrites(closed, [...closed].reverse())).toBe(true);
  expect(sameOverwrites(closed, withPrivate(closed, "everyone", false))).toBe(false);
});

it("invites an address or a username, as typed", async () => {
  const api = { invite: vi.fn(async () => ({})), inviteByUsername: vi.fn(async () => ({})) };
  await inviteTyped(api as never, "s", " ana@example.com ");
  expect(api.invite).toHaveBeenCalledWith("s", "ana@example.com");
  await inviteTyped(api as never, "s", "@ben");
  expect(api.inviteByUsername).toHaveBeenCalledWith("s", "ben");
  const now = Date.parse("2026-01-01T00:00:00Z");
  expect(expiresLine("2026-01-01T09:00:00Z", now)).toBe("Expires today");
  expect(expiresLine("2026-01-05T00:00:00Z", now)).toBe("Expires in 4 days");
});

it("asks for what a channel still needs", () => {
  const draft = { title: "", people: [], categoryId: "", access: undefined as never };
  expect(channelProblem({ ...draft, mode: "direct" }, false)?.people).toBeTruthy();
  expect(channelProblem({ ...draft, mode: "group" }, false)?.title).toBeTruthy();
  expect(channelProblem({ ...draft, mode: "group", title: "news" }, false)).toBeUndefined();
  expect(allowedModes({ manage: false, direct: true })).toEqual(["direct", "space_group"]);
});
