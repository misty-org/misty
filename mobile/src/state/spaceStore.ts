import { botSummary } from "@misty/agent-kit/bots/botConversations";
import { avatarOutline } from "@misty/live/spaces/avatarDecoration";
import { channelAudience } from "@misty/live/spaces/channelAudience";
import { createSpaceChannelsAPI } from "@misty/live/spaces/channelsApi";
import type { SpaceChannelCategory, SpaceConversation } from "@misty/live/spaces/conversationTypes";
import type { SpaceMember } from "@misty/live/spaces/memberTypes";
import { createSpaceMembersAPI } from "@misty/live/spaces/membersApi";
import type { SpaceRoleDef } from "@misty/live/spaces/roleTypes";
import { createSpaceRolesAPI } from "@misty/live/spaces/rolesApi";
import { createJoinRequestsAPI, createSpaceSecurityAPI } from "@misty/live/spaces/securityApi";
import { channelReaders, memberColor } from "@misty/live/spaces/spaceRights";
import type { SpaceRequest } from "@misty/live/spaces/spaceRequest";
import type { Space, SpaceInvitation } from "@misty/live/spaces/spaceTypes";
import { createSpaceLifecycleAPI } from "@misty/live/spaces/spacesApi";
import { useMemo } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useAccount } from "./accountStore";
import { reasonOf } from "./reason";
import { useBots } from "./botStore";
import { currentUserId, rolesOf, useChats } from "./chatStore";
import { defaultChatId, type Chat, type Person } from "./chatTypes";
import { keptOnPhone } from "./kept";
import { onPeopleStatus, statusOf } from "./peopleStatus";
import { server, ServerError } from "./server";
import { useSharedBuildChats } from "./sharedBuildChatsStore";
import { useShared } from "./sharedStore";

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
  /** Unread messages in the Space's own channel. */
  unread: number;
};

type SpaceState = {
  /** Left out until the server answered once. */
  records?: Record<string, SpaceRecord>;
  /** The ones that ask for two-factor authentication, which this person doesn't have on. Nothing in them can be read. */
  closed: Space[];
  /** The server said there is no Space this person can open. Left out until it answered, so nobody offline is taken for someone without one. */
  none?: boolean;
  /** What others asked this person to join. */
  invitations: SpaceInvitation[];
  problem?: string;
  load: () => Promise<void>;
  /** Reads one Space again, or only its channels and what is unread in them. */
  reload: (id: string, part?: "channels") => Promise<void>;
  /** Does something in a Space, then shows how the server has it now. */
  change: <T>(work: () => Promise<T>) => Promise<T>;
};

async function read(space: Space): Promise<SpaceRecord> {
  const [{ members }, roles, { conversations, categories = [], everyone_unread_count: unread = 0 }] = await Promise.all([
    spaceApi.members(space.id),
    spaceApi.roles(space.id),
    spaceApi.conversations(space.id),
  ]);
  return { space, members, roles: roles.sort((a, b) => b.position - a.position), conversations, categories, unread };
}

/** Whether a Space that can't be read is closed to people without two-factor. The server only says no, so its settings are asked for too, as on the desktop. */
const isClosed = async (space: Space, reason: unknown) =>
  !useAccount.getState().account?.twoFactor &&
  reason instanceof ServerError &&
  reason.status === 403 &&
  (await spaceApi.security.get(space.id).then(
    () => false,
    (refused: unknown) => refused instanceof ServerError && refused.status === 403,
  ));

/** The Bots that are at something right now, as one text so a change of it is easy to see. */
const workingBots = () => {
  const { bots, conversations } = useBots.getState();
  return bots.flatMap((bot) => (botSummary(conversations, bot.id).state === "working" ? [bot.id] : [])).join(" ");
};

/** The person's own Bots, who can be named in a chat but aren't in it. */
const botPeople = (ownerId: string): Person[] => {
  const working = new Set(workingBots().split(" "));
  return useBots
    .getState()
    .bots
    .filter((bot) => !bot.disabled_at)
    .map((bot) => ({ id: bot.id, name: bot.name, ownerId, line: bot.card.job || undefined, presence: working.has(bot.id) ? "working" : "idle" }));
};

/** Everyone the Spaces hold, with how they are right now. */
function everyone(records: SpaceRecord[]): Person[] {
  const members = new Map(records.flatMap((record) => record.members.map((member) => [member.user_id, member] as const)));
  return [
    ...[...members.values()].map((member): Person => ({ id: member.user_id, name: member.name, picture: member.avatar_version || undefined, outline: avatarOutline(member.avatar_decoration), portrait: member.portrait_slot ?? undefined, ...statusOf(member.user_id) })),
    ...botPeople(currentUserId()),
  ];
}

const chatsOf = ({ space, members, roles, conversations, unread }: SpaceRecord): Chat[] => [
  {
    id: defaultChatId(space.id),
    spaceId: space.id,
    kind: "text",
    name: space.general_channel_name || "general",
    memberIds: members.map((member) => member.user_id),
    unread,
  },
  ...conversations.map((item): Chat => {
    const audience = channelAudience(item);
    return {
      id: item.id,
      spaceId: space.id,
      // The phone has no forum page, so a forum opens as a text channel.
      kind: audience !== "space" ? audience : item.kind === "voice" ? "voice" : "text",
      // The other person may have left the Space, and then nobody in it has their name.
      name: audience === "direct" ? (item.left_name ?? "") : item.title,
      memberIds: audience === "space" ? channelReaders(item, members, roles).map((member) => member.user_id) : item.participants.flatMap((person) => person.user_id ?? []),
      unread: item.unread_count ?? 0,
    };
  }),
];

/** Puts the Spaces' people and channels where Social draws them from. Only what is muted is the phone's own. */
function show(records: SpaceRecord[]) {
  useChats.setState((state) => {
    const muted = new Set(state.chats.flatMap((chat) => (chat.muted ? [chat.id] : [])));
    return {
      chats: records.flatMap(chatsOf).map((chat) => (muted.has(chat.id) ? { ...chat, muted: true } : chat)),
      people: everyone(records),
      spaces: records.map(({ space, members }) => ({ id: space.id, name: space.name, memberIds: members.map((member) => member.user_id) })),
      spaceId: records.some(({ space }) => space.id === state.spaceId) ? state.spaceId : (records[0]?.space.id ?? ""),
    };
  });
}

let latest = 0;

/** The person's Spaces. The server keeps them, so no computer has to be awake. */
export const useSpaces = create<SpaceState>()(
  persist(
    (set, get) => ({
      closed: [],
      invitations: [],
      load: async () => {
        const asked = ++latest;
        try {
          const { spaces, invitations } = await request<{ spaces: Space[]; invitations: SpaceInvitation[] }>("/spaces");
          const results = await Promise.allSettled(spaces.map(read));
          const shut = await Promise.all(results.map((result, index) => result.status === "rejected" && isClosed(spaces[index]!, result.reason)));
          // A newer question's answer must not be replaced by an older one.
          if (asked !== latest) return;
          const before = get().records;
          const records = results.flatMap((result, index) => {
            const last = shut[index] ? undefined : before?.[spaces[index]!.id];
            return result.status === "fulfilled" ? result.value : last ? { ...last, space: spaces[index]! } : [];
          });
          const failed = results.find((result, index): result is PromiseRejectedResult => result.status === "rejected" && !shut[index]);
          const nextRecords = Object.fromEntries(records.map((item) => [item.space.id, item]));
          set({ records: nextRecords, closed: spaces.filter((_, index) => shut[index]), none: spaces.every((_, index) => shut[index]), invitations, problem: failed && reasonOf(failed.reason) });
          if (before) {
            const { forgetSpace } = useShared.getState();
            const forgetBuildChats = useSharedBuildChats.getState().forgetSpace;
            for (const oldSpaceId of Object.keys(before)) {
              if (!nextRecords[oldSpaceId]) {
                forgetSpace(oldSpaceId);
                forgetBuildChats(oldSpaceId);
              }
            }
          }
          show(records);
        } catch (reason) {
          if (asked === latest) set({ problem: reasonOf(reason) });
        }
      },
      reload: async (id, part) => {
        const before = get().records?.[id];
        if (!before) return;
        const next: SpaceRecord =
          part === "channels"
            ? await spaceApi.conversations(id).then(({ conversations, categories = [], everyone_unread_count: unread = 0 }) => ({ ...before, conversations, categories, unread }))
            : await read(before.space);
        const { records } = get();
        // It can be gone, or be read in full, while this was on its way.
        if (!records?.[id]) return;
        const now = { ...records, [id]: part ? { ...records[id], conversations: next.conversations, categories: next.categories, unread: next.unread } : next };
        set({ records: now });
        show(Object.values(now));
      },
      change: async (work) => {
        try {
          return await work();
        } finally {
          // Some of it can have happened before it failed.
          await get().load();
        }
      },
    }),
    {
      name: "spaces",
      version: 2,
      storage: keptOnPhone(),
      partialize: ({ records, invitations }) => ({ records, invitations }),
    },
  ),
);

const redraw = () => {
  const { records } = useSpaces.getState();
  if (records) useChats.setState({ people: everyone(Object.values(records)) });
};
onPeopleStatus(redraw);
let atWork = workingBots();
useBots.subscribe((state, before) => {
  if (state.bots === before.bots && state.conversations === before.conversations) return;
  const now = workingBots();
  if (state.bots === before.bots && now === atWork) return;
  atWork = now;
  redraw();
});
useAccount.subscribe((state, before) => {
  if (state.account?.twoFactor && !before.account?.twoFactor && useSpaces.getState().closed.length) void useSpaces.getState().load();
  if (state.account?.id !== before.account?.id && before.account) useSpaces.setState({ records: undefined, closed: [], none: undefined, invitations: [], problem: undefined });
});
rolesOf.current = (spaceId) => (useSpaces.getState().records?.[spaceId]?.roles ?? []).filter((role) => role.mentionable && !role.is_default);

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
  const inside = [currentUserId(), ...personIds];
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
