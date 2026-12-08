import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ErrorState,
  MemberAgentRow,
  MemberAgents,
  MemberGroupHeading,
  MemberList,
  MemberRow,
  type MemberPresence,
} from "@misty/ui";
import { openAgentThread, useMistyStore, useAgentsNow } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useNow } from "@/shared/hooks/use_now";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";
import { MemberRolesMenu } from "@/features/spaces/roles/MemberRolesMenu";
import { loadSpaceMembers } from "@/features/spaces/chat/load_space_members";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import {
  doingLabel,
  memberAgentsIn,
  useMemberAgents,
  type MemberAgentStatus,
} from "@/features/spaces/list/member_agents";
import { spaceAgentStatuses } from "@/features/spaces/list/SpaceAgentsBroadcast";
import { memberColor, memberRoles, useSpaceRoles } from "@/features/spaces/roles/use_space_roles";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { useVoicePresence } from "@/features/spaces/list/voice_presence";
import { useSpaceConversations } from "@/features/spaces/chat/sidebar/use_space_conversations";
import { appEntry } from "@/features/spaces/apps/third_party_apps";
import { ChatAgentAvatar, ChatAvatar } from "./ChatAvatar";

interface Row {
  key: string;
  name: string;
  presence: MemberPresence;
  line: string;
  member: SpaceMember;
  agents: MemberAgentStatus[];
}

function agentLine(agent: MemberAgentStatus) {
  const file = agent.files?.[0]?.split("/").pop();
  return file ? `Editing ${file}` : doingLabel(agent.doing, agent.state);
}

function topHoisted(member: SpaceMember, roles: SpaceRoleDef[] | undefined) {
  return memberRoles(member, roles).find((role) => role.hoist)?.id;
}

export function ChatMemberList(props: {
  space: Space;
  spaceId: string;
  currentUserId?: string;
  visibleTo?: (member: SpaceMember) => boolean;
  lead?: ReactNode;
}) {
  const { spaceId } = props;
  const now = useNow();
  const people = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (people) return;
    let active = true;
    setFailed(false);
    void loadSpaceMembers(spaceId).catch(() => {
      if (active) setFailed(true);
    });
    return () => {
      active = false;
    };
  }, [people, spaceId, attempt]);
  const viewers = useSpacesStore((state) => state.presenceBySpace[spaceId]);
  const accounts = useAccountPresence((state) => state.byUser);
  const voice = useVoicePresence((state) => state.bySpace[spaceId]);
  const inVoice = Object.values(voice ?? {}).some((people) => people.length > 0);
  const { conversations } = useSpaceConversations(inVoice ? spaceId : "");
  const heard = useMemberAgents((state) => state.bySpace[spaceId]);
  const roles = useSpaceRoles(spaceId);
  const { agents } = useAgentsNow();
  const agentChats = useMistyStore((state) => state.conversations);
  const mine = useMemo(
    () => spaceAgentStatuses(agents, spaceId, agentChats),
    [agents, spaceId, agentChats],
  );
  const groups = useMemo(() => {
    const here = new Set((viewers ?? []).map((viewer) => viewer.user_id));
    if (props.currentUserId) here.add(props.currentUserId);
    const activity = new Map<string, string>();
    for (const [channelId, people] of Object.entries(voice ?? {})) {
      const channel = conversations.find((conversation) => conversation.id === channelId);
      for (const userId of people) if (channel) activity.set(userId, `In ${channel.title}`);
    }
    for (const viewer of viewers ?? []) {
      if (activity.has(viewer.user_id)) continue;
      if (viewer.place === "app" && viewer.item_id) {
        const name = appEntry({ app_id: viewer.item_id })?.name ?? viewer.item_id;
        activity.set(viewer.user_id, `In ${name}`);
      }
    }
    const atWork = new Map<string, MemberAgentStatus[]>();
    const keep = (userId: string, agent: MemberAgentStatus) => {
      if (agent.state === "resting") return;
      const known = atWork.get(userId) ?? [];
      if (known.some((item) => item.id === agent.id)) return;
      atWork.set(userId, [...known, agent]);
    };
    if (props.currentUserId) for (const agent of mine) keep(props.currentUserId, agent);
    for (const { userId, agent } of memberAgentsIn(
      { bySpace: { [spaceId]: heard ?? {} } },
      spaceId,
      now,
    ))
      keep(userId, agent);
    const rows: Row[] = (people ?? [])
      .filter((member) => !props.visibleTo || props.visibleTo(member))
      .map((member) => {
        const account = accounts[member.user_id];
        const presence: MemberPresence = account
          ? account
          : here.has(member.user_id)
            ? "online"
            : "offline";
        const line = presence === "offline" ? "" : (activity.get(member.user_id) ?? "");
        const key = member.user_id;
        const agents = atWork.get(member.user_id) ?? [];
        return { key, name: member.name, member, presence, line, agents };
      })
      .sort((left, right) => left.name.localeCompare(right.name));
    const out: { title: string; rows: Row[] }[] = [];
    const take = (
      title: string,
      pick: (item: (typeof rows)[number]) => boolean,
      pool: typeof rows,
    ) => {
      const picked = pool.filter(pick);
      if (picked.length) out.push({ title, rows: picked });
      return pool.filter((item) => !picked.includes(item));
    };
    let rest = rows;
    for (const role of (roles ?? []).filter((item) => item.hoist && !item.is_default))
      rest = take(
        role.name,
        (item) => item.presence !== "offline" && topHoisted(item.member, roles) === role.id,
        rest,
      );
    rest = take("Online", (item) => item.presence !== "offline", rest);
    take("Offline", () => true, rest);
    return out;
  }, [heard, people, mine, now, props, roles, spaceId, viewers, accounts, voice, conversations]);

  if (!people && failed)
    return (
      <MemberList label="Members">
        <ErrorState
          inline
          title="Members couldn’t load"
          action={{
            label: "Try again",
            variant: "secondary",
            onClick: () => setAttempt((count) => count + 1),
          }}
        />
      </MemberList>
    );
  return (
    <MemberList label="Members" loading={!people}>
      {props.lead}
      {groups.map((group) => (
        <Fragment key={group.title}>
          <MemberGroupHeading title={group.title} count={group.rows.length} />
          {group.rows.map((item) => (
            <Fragment key={item.key}>
              <MemberItem
                space={props.space}
                member={item.member}
                presence={item.presence}
                line={item.line}
                color={memberColor(item.member, roles)}
                isMe={item.member.user_id === props.currentUserId}
              />
              <MemberAgents>
                {item.agents.map((agent) => (
                  <MemberAgentRow
                    key={agent.id}
                    face={<ChatAgentAvatar agentId={agent.id} name={agent.name} size="xs" />}
                    name={agent.name}
                    state={agent.state === "needs-you" ? "waiting" : "working"}
                    doing={agentLine(agent) || undefined}
                    onOpen={() =>
                      openAgentThread(agent.id, undefined, (route) => requestOpenRoute(route))
                    }
                  />
                ))}
              </MemberAgents>
            </Fragment>
          ))}
        </Fragment>
      ))}
    </MemberList>
  );
}

function MemberItem(props: {
  space: Space;
  member: SpaceMember;
  presence: MemberPresence;
  line: string;
  color?: string;
  isMe: boolean;
}) {
  const picture = useMemberPicture(props.member.user_id, props.member.avatar_version);
  return (
    <MemberRolesMenu space={props.space} member={props.member}>
      <MemberRow
        avatar={
          <ChatAvatar
            id={props.member.user_id}
            name={props.member.name}
            src={picture ?? undefined}
            size="default"
            outline={avatarOutline(props.member.avatar_decoration)}
          />
        }
        name={props.member.name}
        color={props.color}
        presence={props.presence === "offline" && props.isMe ? "online" : props.presence}
        line={props.line || undefined}
      />
    </MemberRolesMenu>
  );
}
