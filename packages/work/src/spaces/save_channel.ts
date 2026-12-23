import { channelAudience } from "./channel_audience";
import { channelLayout, channelsIn } from "./channel_layout";
import { accessChanged, applyRoleAccess, readAllowedRoles } from "./channel_role_access";
import type { RoleAccess } from "./channel_role_access";
import type { createSpaceChannelsAPI } from "./channels_api";
import type { SpaceChannelCategory, SpaceConversation } from "./conversation_types";
import type { createSpaceRolesAPI } from "./roles_api";
import type { SpaceRoleDef } from "./role_types";

/** Who talks in a channel: everyone in the Space, one other person, or some of its people. */
export type ChannelMode = "group" | "direct" | "space_group" | "voice";

export const channelNameLimit = 80;

export interface ChannelDraft {
  title: string;
  mode: ChannelMode;
  /** Who else is in a direct chat or a private group. */
  people: string[];
  /** Empty for no category. */
  categoryId: string;
  access: RoleAccess;
}

export function allowedModes(can: { manage: boolean; direct: boolean }): ChannelMode[] {
  return [
    ...(can.manage ? (["group", "voice"] as const) : []),
    ...(can.direct ? (["direct", "space_group"] as const) : []),
  ];
}

/** What is missing before a channel can be saved, and where. */
export function channelProblem(
  draft: ChannelDraft,
  editing: boolean,
): { people?: string; title?: string } | undefined {
  if (!editing && draft.mode === "direct" && !draft.people.length)
    return { people: "Pick who to talk to." };
  if (!editing && draft.mode === "space_group" && !draft.people.length)
    return { people: "Pick at least one person in this Space." };
  if (draft.mode !== "direct" && draft.mode !== "space_group" && !draft.title.trim())
    return { title: "Give the channel a name." };
  return undefined;
}

type Api = Pick<
  ReturnType<typeof createSpaceChannelsAPI>,
  "createConversation" | "updateConversation" | "placeConversation"
> &
  Pick<ReturnType<typeof createSpaceRolesAPI>, "setChannelOverwrites">;

/** Makes a channel or changes one: its name, then its place, then who can see it. */
export async function saveChannel(
  api: Api,
  draft: ChannelDraft,
  space: {
    id: string;
    personal?: boolean;
    conversations: SpaceConversation[];
    categories: SpaceChannelCategory[];
    roles: SpaceRoleDef[] | undefined;
    /** Keeps seeing a channel they make private. */
    me?: string;
  },
  conversation?: SpaceConversation | null,
): Promise<SpaceConversation> {
  const name = draft.title.trim().slice(0, channelNameLimit);
  const known = space.categories.some((item) => item.id === draft.categoryId)
    ? draft.categoryId
    : "";
  let saved = conversation
    ? await api.updateConversation(space.id, conversation.id, name)
    : await create(api, space.id, draft, name, known || null);
  if (conversation && known !== (conversation.category_id ?? "")) {
    const target = channelsIn(channelLayout(space.conversations, space.categories), known).filter(
      (item) =>
        item.id !== conversation.id &&
        (channelAudience(item) === "space") === (channelAudience(conversation) === "space"),
    );
    saved = await api.placeConversation(
      space.id,
      conversation.id,
      known || null,
      target.at(-1)?.id ?? null,
    );
  }
  const everyone = space.roles?.find((role) => role.is_default)?.id;
  const custom = (space.roles ?? []).filter((role) => !role.is_default);
  const shared = conversation
    ? channelAudience(conversation) === "space"
    : draft.mode === "group" || draft.mode === "voice";
  if (space.personal || !everyone || !shared) return saved;
  const before = readAllowedRoles(conversation, everyone, custom);
  if (!accessChanged(before, draft.access)) return saved;
  return api.setChannelOverwrites(
    space.id,
    saved.id,
    applyRoleAccess(saved.overwrites, everyone, custom, draft.access, space.me),
  );
}

function create(
  api: Api,
  spaceId: string,
  { mode, people }: ChannelDraft,
  name: string,
  categoryId: string | null,
) {
  if (mode === "direct")
    return api.createConversation(spaceId, "", {
      audience: "direct",
      userId: people[0],
      categoryId,
    });
  if (mode === "space_group")
    return api.createConversation(spaceId, name, {
      audience: "group",
      participantUserIds: people,
      categoryId,
    });
  return api.createConversation(spaceId, name, {
    kind: mode === "voice" ? "voice" : "text",
    categoryId,
  });
}
