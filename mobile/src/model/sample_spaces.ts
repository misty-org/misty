import type { SpaceChannelCategory, SpaceConversation } from "@misty/work/spaces/conversation_types";
import type { SpaceMember } from "@misty/work/spaces/member_types";
import type { ChannelOverwrite, SpacePermission, SpaceRoleDef } from "@misty/work/spaces/role_types";
import type { SpaceJoinRequest, SpaceSecurity } from "@misty/work/spaces/security_api";
import type { Space, SpaceInvitation } from "@misty/work/spaces/space_types";
import { chats, me, people, spaces } from "./chat_sample";
import { defaultChatId, type Chat } from "./chat_types";
import { now, refuse, type Route } from "./sample_route";

// Invented Spaces that change as the server's do. Delete this file when the real client lands.

type Kept = {
  space: Space;
  members: SpaceMember[];
  roles: SpaceRoleDef[];
  categories: SpaceChannelCategory[];
  conversations: SpaceConversation[];
  invitations: SpaceInvitation[];
  requests: SpaceJoinRequest[];
  security: SpaceSecurity;
};

const day = 86_400_000;
const later = (days: number) => new Date(Date.now() + days * day).toISOString();
let made = 0;
const id = (kind: string) => `${kind}-${++made}`;
const dated = () => ({ created_at: now(), updated_at: now() });
const link = () => `misty://open/invite/sample${Date.now()}invitation`;

const everyday: SpacePermission[] = [
  "messages.read", "messages.write", "messages.react", "threads.create", "attachments.upload", "direct.start",
  "voice.connect", "voice.speak", "voice.video", "voice.screen", "artifacts.write", "projects.create", "space.leave",
];

const everyoneIn = (space: string) => `everyone-${space}`;
const role = (space: string, name: string, color: string, position: number, permissions: SpacePermission[], fields: Partial<SpaceRoleDef> = {}): SpaceRoleDef => ({
  id: fields.is_default ? everyoneIn(space) : id("role"),
  space_id: space, name, color, position, permissions, hoist: false, mentionable: true, is_default: false, ...dated(), ...fields,
});

const memberOf = (space: string, user: string, owner: string, roleIds: string[] = []): SpaceMember => {
  const person = people.find((item) => item.id === user);
  return {
    space_id: space, user_id: user, name: person?.name ?? user, email: `${user}@example.com`,
    role: user === owner ? "owner" : "member", joined_at: now(), read_message_seq: 0, role_ids: roleIds,
  };
};

/** Only these roles see it. */
const only = (space: string, roles: SpaceRoleDef[]): ChannelOverwrite[] => [
  { role_id: everyoneIn(space), allow: [], deny: ["messages.read"] },
  { user_id: me, allow: ["messages.read"], deny: [] },
  ...roles.map((item): ChannelOverwrite => ({ role_id: item.id, allow: ["messages.read"], deny: [] })),
];

function start(space: string, owner: string, roles: SpaceRoleDef[], given: Record<string, SpaceRoleDef[]>, closed: Record<string, SpaceRoleDef[]>): Kept {
  const { name, memberIds } = spaces.find((item) => item.id === space)!;
  const persons = memberIds.filter((user) => !people.find((item) => item.id === user)?.ownerId);
  const inside: (Chat & { category?: string })[] = chats.filter((chat) => chat.spaceId === space && chat.id !== defaultChatId(space));
  const names = [...new Set(["Text Channels", ...inside.flatMap((chat) => chat.category ?? [])])];
  const categories = names.map((title, position): SpaceChannelCategory => ({ id: id("category"), space_id: space, name: title, default: !position, position, ...dated() }));
  const members = persons.map((user) => memberOf(space, user, owner, (given[user] ?? []).map((item) => item.id)));
  return {
    space: {
      id: space, owner_user_id: owner, name, role: owner === me ? "owner" : "member", member_count: persons.length, pending_count: 0, is_shared: true,
      general_channel_name: "general", permissions: everyday, ...dated(),
    },
    members,
    roles: [role(space, "Everyone", "", 0, everyday, { is_default: true }), ...roles],
    categories,
    conversations: inside.map((chat, position): SpaceConversation => ({
      id: chat.id, space_id: space, title: chat.name, kind: chat.kind === "voice" ? "voice" : "text",
      audience: chat.kind === "direct" || chat.kind === "group" ? chat.kind : "space",
      created_by_user_id: owner, unread_count: chat.unread, position, ...dated(),
      category_id: categories.find((item) => item.name === chat.category)?.id ?? null,
      overwrites: closed[chat.id] ? only(space, closed[chat.id]!) : [],
      participants: chat.memberIds.map((user) => ({ kind: "person", user_id: user, name: people.find((item) => item.id === user)?.name ?? user, joined_at: now() })),
    })),
    invitations: [], requests: [], security: { approve_joins: false, require_second_factor: false },
  };
}

const admin = role("harbor", "Admin", "#eab7ab", 3, ["administrator"], { hoist: true });
const engineering = role("harbor", "Engineering", "#a0c4d4", 2, ["channels.manage", "tasks.manage"], { hoist: true });
const design = role("harbor", "Design", "#d3b3c9", 1, []);
const kept: Kept[] = [
  start(
    "harbor", me, [design, engineering, admin],
    { ana: [admin, engineering], theo: [engineering], priya: [engineering], marcus: [engineering], lena: [design], noor: [design] },
    { design: [design, admin], orders: [engineering], incidents: [engineering] },
  ),
  start("trail", "theo", [role("trail", "Trip leader", "#c5cf8e", 1, ["channels.manage"])], {}, {}),
];
Object.assign(kept[0]!, {
  invitations: [
    { id: id("invite"), space_id: "harbor", space_name: "Harbor Goods", invited_email: "june@example.com", invited_by_user_id: me, inviter_name: "You", link: link(), expires_at: later(5), created_at: now() },
  ],
  requests: [{ user_id: "ravi", name: "Ravi Nair", avatar_version: 0, invited_by_user_id: "ana", invited_by_name: "Ana Ruiz", created_at: now() }],
  security: { approve_joins: true, require_second_factor: false },
} satisfies Partial<Kept>);

/** What others asked this person to join. */
const asked: SpaceInvitation[] = [
  { id: "asked-market", space_id: "market", space_name: "Weekend Market", invited_email: "you@example.com", invited_by_user_id: "lena", inviter_name: "Lena Hoff", expires_at: later(6), created_at: now() },
];

const of = (space = "") => {
  const found = kept.find((item) => item.space.id === space);
  if (!found) throw refuse("You no longer have access to this Space.", 403);
  return found;
};
function pick<Item>(list: readonly Item[], matches: (item: Item) => boolean): Item {
  const item = list.find(matches);
  if (!item) throw refuse("That Space item no longer exists.", 404);
  return item;
}
function drop<Item>(list: Item[], matches: (item: Item) => boolean) {
  const at = list.findIndex(matches);
  if (at >= 0) list.splice(at, 1);
  return {};
}
const shown = (item: Kept): Space => ({ ...item.space, member_count: item.members.length, pending_count: item.invitations.length });
const channel = (space: string | undefined, conversation: string | undefined) => pick(of(space).conversations, (item) => item.id === conversation);

function add(name: string): Kept {
  const space = id("space");
  const fresh: Kept = {
    space: { id: space, owner_user_id: me, name, role: "owner", member_count: 1, pending_count: 0, is_shared: false, general_channel_name: "general", ...dated() },
    members: [memberOf(space, me, me)],
    roles: [role(space, "Everyone", "", 0, everyday, { is_default: true })],
    categories: ["Text Channels", "Voice Channels"].map((title, position) => ({ id: id("category"), space_id: space, name: title, default: !position, position, ...dated() })),
    conversations: [], invitations: [], requests: [], security: { approve_joins: false, require_second_factor: false },
  };
  kept.push(fresh);
  return fresh;
}

/** Puts something after another of its kind, or first. */
function placed<Item extends { id: string; position?: number }>(list: Item[], item: Item, after: string) {
  const rest = list.filter((each) => each !== item).sort((a, b) => (a.position ?? 0) - (b.position ?? 0));
  rest.splice(after ? rest.findIndex((each) => each.id === after) + 1 : 0, 0, item);
  rest.forEach((each, position) => (each.position = position));
}

const S = "^/spaces/([^/]+)";
const at = (rest: string) => new RegExp(`${S}${rest}$`);
export const spaceRoutes: Route[] = [
  ["GET", /^\/spaces$/, () => ({ spaces: kept.map(shown), invitations: asked })],
  ["POST", /^\/spaces$/, ({ name }) => ({ space: shown(add(name)) })],
  ["GET", /^\/me\/space-people$/, () => ({ people: people.filter((item) => item.id !== me && !item.ownerId).map((item) => ({ user_id: item.id, name: item.name, email: `${item.id}@example.com` })) })],
  ["POST", /^\/spaces\/invitations\/([^/]+)\/(accept|decline)$/, (_, invite, answer) => {
    const { space_name } = pick(asked, (item) => item.id === invite);
    drop(asked, (item) => item.id === invite);
    return answer === "accept" ? shown(add(space_name)) : {};
  }],
  ["GET", /^\/space-invitations\/([^/]+)$/, () => ({ space_name: "Book Club", inviter_name: "Sam Okafor", invited_email: "you@example.com", expires_at: later(3) })],
  ["POST", /^\/space-invitations\/([^/]+)$/, () => shown(add("Book Club"))],
  ["PATCH", at(""), (change, space) => {
    Object.assign(of(space).space, change);
    return shown(of(space));
  }],
  ["DELETE", at(""), ({ confirmation }, space) => {
    if (confirmation !== of(space).space.name) throw refuse("Type the Space's name to delete it.", 400);
    return drop(kept, (item) => item.space.id === space);
  }],
  ["POST", at("/leave"), (_, space) => drop(kept, (item) => item.space.id === space)],
  ["POST", at("/transfer"), ({ user_id }, space) => {
    const { space: found, members } = of(space);
    for (const member of members) member.role = member.user_id === user_id ? "owner" : "member";
    Object.assign(found, { owner_user_id: user_id, role: "member" });
    return {};
  }],
  ["GET", at("/members"), (_, space) => ({ members: of(space).members })],
  ["DELETE", at("/members/([^/]+)"), (_, space, user) => drop(of(space).members, (item) => item.user_id === user)],
  ["PUT", at("/members/([^/]+)/roles"), ({ role_ids }, space, user) => Object.assign(pick(of(space).members, (item) => item.user_id === user), { role_ids })],
  ["GET", at("/invitations"), (_, space) => ({ invitations: of(space).invitations })],
  ["POST", at("/invitations"), ({ email, username }, space) => {
    const { space: found, invitations } = of(space);
    if (username === "nobody") throw refuse("Nobody has that username.", 404);
    const invite: SpaceInvitation = {
      id: id("invite"), space_id: found.id, space_name: found.name, invited_email: email ?? "", invited_user_name: username, by_account: Boolean(username),
      invited_by_user_id: me, link: link(), expires_at: later(7), created_at: now(),
    };
    invitations.push(invite);
    return invite;
  }],
  ["POST", at("/invitations/([^/]+)/resend"), (_, space, invite) => Object.assign(pick(of(space).invitations, (item) => item.id === invite), { link: link(), expires_at: later(7) })],
  ["DELETE", at("/invitations/([^/]+)"), (_, space, invite) => drop(of(space).invitations, (item) => item.id === invite)],
  ["GET", at("/security"), (_, space) => of(space).security],
  ["PUT", at("/security"), (change, space) => Object.assign(of(space).security, change)],
  ["GET", at("/join-requests"), (_, space) => ({ requests: of(space).requests })],
  ["POST", at("/join-requests/([^/]+)"), ({ approve }, space, user) => {
    const { members, requests } = of(space);
    const { name } = pick(requests, (item) => item.user_id === user);
    drop(requests, (item) => item.user_id === user);
    if (approve) members.push({ ...memberOf(space!, user!, ""), name });
    return {};
  }],
  ["GET", at("/roles"), (_, space) => ({ roles: of(space).roles })],
  ["POST", at("/roles"), (input, space) => {
    const { roles } = of(space);
    for (const each of roles) if (!each.is_default) each.position += 1;
    const fresh = role(space!, "New role", "", 1, [], input);
    roles.push(fresh);
    return fresh;
  }],
  ["PUT", at("/roles/order"), ({ role_ids }, space) => {
    const order = role_ids as unknown as string[];
    for (const each of of(space).roles) if (!each.is_default) each.position = order.length - order.indexOf(each.id);
    return { roles: of(space).roles };
  }],
  ["PATCH", at("/roles/([^/]+)"), (input, space, found) => Object.assign(pick(of(space).roles, (item) => item.id === found), input)],
  ["DELETE", at("/roles/([^/]+)"), (_, space, found) => {
    for (const member of of(space).members) member.role_ids = member.role_ids?.filter((each) => each !== found);
    return drop(of(space).roles, (item) => item.id === found);
  }],
  ["GET", at("/conversations"), (_, space) => ({ conversations: of(space).conversations, categories: of(space).categories })],
  ["POST", at("/conversations"), ({ title, kind, audience, user_id, participant_user_ids, category_id }, space) => {
    const { conversations, members } = of(space);
    const inside = [me, ...((participant_user_ids as unknown as string[] | undefined) ?? (user_id ? [user_id] : []))];
    const fresh: SpaceConversation = {
      id: id("channel"), space_id: space!, title: title ?? "", kind: kind ?? "text", audience: audience ?? "space", created_by_user_id: me, category_id: category_id ?? null,
      participants: members.filter((item) => inside.includes(item.user_id)).map((item) => ({ kind: "person", user_id: item.user_id, name: item.name, joined_at: now() })),
      overwrites: [], position: conversations.length, ...dated(),
    };
    conversations.push(fresh);
    return fresh;
  }],
  ["PATCH", at("/conversations/([^/]+)"), ({ title }, space, found) => Object.assign(channel(space, found), { title })],
  ["DELETE", at("/conversations/([^/]+)"), (_, space, found) => drop(of(space).conversations, (item) => item.id === found)],
  ["POST", at("/conversations/([^/]+)/hide"), (_, space, found) => drop(of(space).conversations, (item) => item.id === found)],
  ["PUT", at("/conversations/([^/]+)/place"), ({ category_id, after_id }, space, found) => {
    const moved = Object.assign(channel(space, found), { category_id: category_id || null });
    placed(of(space).conversations, moved, after_id);
    return moved;
  }],
  ["PUT", at("/conversations/([^/]+)/overwrites"), ({ overwrites }, space, found) => Object.assign(channel(space, found), { overwrites })],
  ["POST", at("/categories"), ({ name }, space) => {
    const { categories } = of(space);
    const fresh: SpaceChannelCategory = { id: id("category"), space_id: space!, name, default: false, position: categories.length, ...dated() };
    categories.push(fresh);
    return fresh;
  }],
  ["PATCH", at("/categories/([^/]+)"), ({ name, after_id }, space, found) => {
    const { categories } = of(space);
    const item = pick(categories, (each) => each.id === found);
    if (name) item.name = name;
    if (after_id !== undefined) placed(categories, item, after_id);
    return item;
  }],
  ["DELETE", at("/categories/([^/]+)"), (_, space, found) => {
    for (const each of of(space).conversations) if (each.category_id === found) each.category_id = null;
    return drop(of(space).categories, (item) => item.id === found);
  }],
];
