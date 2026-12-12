import type { PermissionChoiceValue } from "@misty/ui";
import type {
  ChannelOverwrite,
  SpaceConversation,
  SpaceMember,
  SpacePermission,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";

export type Who = { kind: "role"; id: string } | { kind: "person"; id: string };

const read: SpacePermission = "messages.read";

export const whoKey = (who: Who) => `${who.kind}:${who.id}`;

export function whoOf(overwrite: ChannelOverwrite): Who | null {
  if (overwrite.user_id) return { kind: "person", id: overwrite.user_id };
  if (overwrite.role_id) return { kind: "role", id: overwrite.role_id };
  return null;
}

const matches = (overwrite: ChannelOverwrite, who: Who) =>
  who.kind === "person" ? overwrite.user_id === who.id : overwrite.role_id === who.id;

export function overwriteFor(overwrites: ChannelOverwrite[] | undefined, who: Who) {
  return (overwrites ?? []).find((overwrite) => matches(overwrite, who));
}

export function choiceOf(
  overwrites: ChannelOverwrite[] | undefined,
  who: Who,
  permission: SpacePermission,
): PermissionChoiceValue {
  const overwrite = overwriteFor(overwrites, who);
  if (overwrite?.allow.includes(permission)) return "allow";
  if (overwrite?.deny.includes(permission)) return "deny";
  return "inherit";
}

function blank(who: Who): ChannelOverwrite {
  return who.kind === "person"
    ? { user_id: who.id, allow: [], deny: [] }
    : { role_id: who.id, allow: [], deny: [] };
}

export function withChoice(
  overwrites: ChannelOverwrite[] | undefined,
  who: Who,
  permission: SpacePermission,
  value: PermissionChoiceValue,
): ChannelOverwrite[] {
  const list = overwrites ?? [];
  const current = overwriteFor(list, who) ?? blank(who);
  const next: ChannelOverwrite = {
    ...current,
    allow: current.allow.filter((item) => item !== permission),
    deny: current.deny.filter((item) => item !== permission),
  };
  if (value === "allow") next.allow.push(permission);
  if (value === "deny") next.deny.push(permission);
  const rest = list.filter((overwrite) => !matches(overwrite, who));
  return next.allow.length || next.deny.length ? [...rest, next] : rest;
}

export function withEntry(overwrites: ChannelOverwrite[] | undefined, who: Who) {
  const list = overwrites ?? [];
  return overwriteFor(list, who) ? list : [...list, blank(who)];
}

export function withoutEntry(overwrites: ChannelOverwrite[] | undefined, who: Who) {
  return (overwrites ?? []).filter((overwrite) => !matches(overwrite, who));
}

export function isPrivate(conversation: SpaceConversation, everyoneId: string | undefined) {
  if (!everyoneId) return false;
  return choiceOf(conversation.overwrites, { kind: "role", id: everyoneId }, read) === "deny";
}

export function withPrivate(
  overwrites: ChannelOverwrite[] | undefined,
  everyoneId: string,
  on: boolean,
  keepIn?: string,
): ChannelOverwrite[] {
  let next = withChoice(
    overwrites,
    { kind: "role", id: everyoneId },
    read,
    on ? "deny" : "inherit",
  );
  if (on && keepIn) next = withChoice(next, { kind: "person", id: keepIn }, read, "allow");
  return next;
}

export function memberHas(
  member: SpaceMember,
  roles: SpaceRoleDef[],
  conversation: SpaceConversation,
  permission: SpacePermission,
): boolean {
  if (member.role === "owner") return true;
  const held = roles.filter(
    (role) => role.is_default || Boolean(member.role_ids?.includes(role.id)),
  );
  if (held.some((role) => role.permissions.includes("administrator"))) return true;
  let has = held.some((role) => role.permissions.includes(permission));
  const overwrites = conversation.overwrites ?? [];
  const everyone = held.find((role) => role.is_default);
  if (everyone) {
    const value = choiceOf(overwrites, { kind: "role", id: everyone.id }, permission);
    if (value !== "inherit") has = value === "allow";
  }
  const values = held
    .filter((role) => !role.is_default)
    .map((role) => choiceOf(overwrites, { kind: "role", id: role.id }, permission));
  if (values.includes("deny")) has = false;
  if (values.includes("allow")) has = true;
  const own = choiceOf(overwrites, { kind: "person", id: member.user_id }, permission);
  if (own !== "inherit") has = own === "allow";
  if (permission !== read && !memberHas(member, roles, conversation, read)) return false;
  return has;
}
