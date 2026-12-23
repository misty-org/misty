import { channelAudience } from "@misty/work/spaces/channel_audience";
import { createSpaceChannelsAPI } from "@misty/work/spaces/channels_api";
import type { SpaceChannelCategory, SpaceConversation } from "@misty/work/spaces/conversation_types";
import type { SpaceMember } from "@misty/work/spaces/member_types";
import { createSpaceMembersAPI } from "@misty/work/spaces/members_api";
import type { SpaceRoleDef } from "@misty/work/spaces/role_types";
import { createSpaceRolesAPI } from "@misty/work/spaces/roles_api";
import { createJoinRequestsAPI, createSpaceSecurityAPI } from "@misty/work/spaces/security_api";
import { channelReaders, memberColor } from "@misty/work/spaces/space_rights";
import type { SpaceRequest } from "@misty/work/spaces/space_request";
import type { Space, SpaceInvitation } from "@misty/work/spaces/space_types";
import { createSpaceLifecycleAPI } from "@misty/work/spaces/spaces_api";
import { useMemo } from "react";
import { create } from "zustand";
import { reasonOf } from "./asked";
import { me, useChats } from "./chat_store";
import { defaultChatId, type Chat } from "./chat_types";
import { server } from "./server";

const request: SpaceRequest = (path, init) => server(path, init);

export const spaceApi = {
  ...createSpaceLifecycleAPI(request),
  ...createSpaceMembersAPI(request),
  ...createSpaceRolesAPI(request),
  ...createSpaceChannelsAPI(request),
  security: createSpaceSecurityAPI(request),
  joinRequests: createJoinRequestsAPI(request),
};

/** A Space as the server has it: who is in it, what they may do, and its channels. */
export type SpaceRecord = {
  space: Space;
  members: SpaceMember[];
  /** The highest first. */
  roles: SpaceRoleDef[];
  conversations: SpaceConversation[];
  categories: SpaceChannelCategory[];
};

type SpaceState = {
  /** Left out until the server answered once. */
  records?: Record<string, SpaceRecord>;
  /** What others asked this person to join. */
  invitations: SpaceInvitation[];
  problem?: string;
  load: () => Promise<void>;
  /** Does something in a Space, then shows how the server has it now. */
  change: <T>(work: () => Promise<T>) => Promise<T>;
};

async function read(space: Space): Promise<SpaceRecord> {
  const [{ members }, roles, { conversations, categories = [] }] = await Promise.all([
    spaceApi.members(space.id),
    spaceApi.roles(space.id),
    spaceApi.conversations(space.id),
  ]);
  return { space, members, roles: roles.sort((a, b) => b.position - a.position), conversations, categories };
}

/** Puts the Spaces' people and channels where Chats draws them from. What it knows of a chat stays. */
function show(records: SpaceRecord[]) {
  useChats.setState((state) => {
    const known = new Map(state.chats.map((chat) => [chat.id, chat]));
    const bots = new Set(state.people.flatMap((person) => (person.ownerId ? [person.id] : [])));
    const botsIn = (id: string) => known.get(id)?.memberIds.filter((each) => bots.has(each)) ?? [];
    const chats = records.flatMap(({ space, members, roles, conversations }): Chat[] => {
      const everyone = members.map((member) => member.user_id);
      const main = defaultChatId(space.id);
      return [
        { ...(known.get(main) ?? { unread: 0 }), id: main, spaceId: space.id, kind: "text", name: space.general_channel_name || "general", memberIds: [...everyone, ...botsIn(main)] },
        ...conversations.map((item): Chat => {
          const audience = channelAudience(item);
          const inside =
            audience === "space"
              ? channelReaders(item, members, roles).map((member) => member.user_id)
              : item.participants.flatMap((person) => person.user_id ?? []);
          return {
            ...(known.get(item.id) ?? { unread: item.unread_count ?? 0 }),
            id: item.id,
            spaceId: space.id,
            kind: audience === "space" ? item.kind : audience,
            name: audience === "direct" ? "" : item.title,
            memberIds: [...inside, ...botsIn(item.id)],
          };
        }),
      ];
    });
    const met = new Set(state.people.map((person) => person.id));
    const fresh = new Map(records.flatMap(({ members }) => members.filter((member) => !met.has(member.user_id)).map((member) => [member.user_id, member])));
    const old = new Map(state.spaces.map((space) => [space.id, space]));
    return {
      chats,
      people: [...state.people, ...[...fresh.values()].map((member) => ({ id: member.user_id, name: member.name, presence: "offline" as const }))],
      spaces: records.map(({ space, members }) => ({
        id: space.id,
        name: space.name,
        memberIds: [...members.map((member) => member.user_id), ...(old.get(space.id)?.memberIds.filter((id) => bots.has(id)) ?? [])],
      })),
      spaceId: records.some(({ space }) => space.id === state.spaceId) ? state.spaceId : (records[0]?.space.id ?? ""),
    };
  });
}

let latest = 0;

/** The person's Spaces. The server keeps them, so no computer has to be awake. */
export const useSpaces = create<SpaceState>((set, get) => ({
  invitations: [],
  load: async () => {
    const asked = ++latest;
    try {
      const { spaces, invitations } = await request<{ spaces: Space[]; invitations: SpaceInvitation[] }>("/spaces");
      const results = await Promise.allSettled(spaces.map(read));
      // A newer question's answer must not be replaced by an older one.
      if (asked !== latest) return;
      const before = get().records;
      const records = results.flatMap((result, index) => {
        const last = before?.[spaces[index]!.id];
        return result.status === "fulfilled" ? result.value : last ? { ...last, space: spaces[index]! } : [];
      });
      const failed = results.find((result) => result.status === "rejected");
      set({ records: Object.fromEntries(records.map((item) => [item.space.id, item])), invitations, problem: failed && reasonOf(failed.reason) });
      show(records);
    } catch (reason) {
      if (asked === latest) set({ problem: reasonOf(reason) });
    }
  },
  change: async (work) => {
    try {
      return await work();
    } finally {
      // Some of it can have happened before it failed.
      await get().load();
    }
  },
}));

export const useSpace = (id: string | undefined): SpaceRecord | undefined => useSpaces((state) => (id ? state.records?.[id] : undefined));

/** Everyone's name color in a Space, by their highest role that has one. */
export function useNameColors(spaceId: string) {
  const record = useSpace(spaceId);
  return useMemo(
    () => new Map(record?.members.flatMap((member) => {
      const color = memberColor(member, record.roles);
      return color ? [[member.user_id, color] as const] : [];
    })),
    [record],
  );
}

/** Opens the chat with exactly these people in the open Space, made if there is none yet. */
export async function openDirect(personIds: string[]): Promise<string> {
  const { chats, spaceId } = useChats.getState();
  const inside = [me, ...personIds];
  const known = chats.find(
    (item) =>
      item.spaceId === spaceId &&
      (item.kind === "direct" || item.kind === "group") &&
      item.memberIds.length === inside.length &&
      inside.every((id) => item.memberIds.includes(id)),
  );
  if (known) return known.id;
  const made = await useSpaces.getState().change(() =>
    spaceApi.createConversation(spaceId, "", personIds.length > 1 ? { audience: "group", participantUserIds: personIds } : { audience: "direct", userId: personIds[0] }),
  );
  return made.id;
}
