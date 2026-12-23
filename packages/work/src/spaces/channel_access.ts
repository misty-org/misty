import type { SpaceConversation } from "./conversation_types";
import type { ChannelOverwrite, SpacePermission } from "./role_types";

export type PermissionChoiceValue = "inherit" | "allow" | "deny";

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

export function sameOverwrites(a: readonly ChannelOverwrite[], b: readonly ChannelOverwrite[]) {
  if (a.length !== b.length) return false;
  const key = (item: ChannelOverwrite) =>
    `${item.role_id ?? ""}:${item.user_id ?? ""}:${[...item.allow].sort().join(",")}:${[...item.deny].sort().join(",")}`;
  const left = a.map(key).sort();
  const right = b.map(key).sort();
  return left.every((item, index) => item === right[index]);
}

/** Who a channel's access page lists: everyone, its roles, its people, then those just added. */
export function accessEntries(
  overwrites: readonly ChannelOverwrite[],
  everyoneId: string | undefined,
  customRoleIds: readonly string[],
  added: readonly Who[],
): Who[] {
  const all: (Who | null)[] = [
    everyoneId ? { kind: "role", id: everyoneId } : null,
    ...customRoleIds
      .filter((id) => overwrites.some((item) => item.role_id === id))
      .map((id): Who => ({ kind: "role", id })),
    ...overwrites.filter((item) => item.user_id).map(whoOf),
    ...added,
  ];
  return [...new Map(all.flatMap((who) => (who ? [[whoKey(who), who] as const] : []))).values()];
}
