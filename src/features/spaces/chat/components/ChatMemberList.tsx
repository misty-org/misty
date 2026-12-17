import { Fragment, useEffect, useMemo, useState } from "react";
import { Users } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  MemberAgentRow,
  MemberAgents,
  MemberGroupHeading,
  MemberList,
  MemberListHeader,
  MemberRow,
  type MemberPresence,
} from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";
import { MemberRolesMenu } from "@/features/spaces/roles/MemberRolesMenu";
import { loadSpaceMembers } from "@/features/spaces/chat/load_space_members";
import {
  doingLabel,
  memberAgentsIn,
  useMemberAgents,
  type MemberAgentStatus,
} from "@/features/spaces/list/member_agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { memberColor, memberRoles, useSpaceRoles } from "@/features/spaces/roles/use_space_roles";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { usePersonOpener } from "@/features/spaces/members/person_opener";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { ChatAgentAvatar, ChatAvatar } from "./ChatAvatar";

interface Row {
  key: string;
  name: string;
  presence: MemberPresence;
  line: string;
  member: SpaceMember;
}

function topHoisted(member: SpaceMember, roles: SpaceRoleDef[] | undefined) {
  return memberRoles(member, roles).find((role) => role.hoist)?.id;
}

export function ChatMemberList(props: {
  space: Space;
  spaceId: string;
  currentUserId?: string;
  visibleTo?: (member: SpaceMember) => boolean;
}) {
  const { spaceId } = props;
  const people = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchValue, setSearchValue] = useState("");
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
  const customStatuses = useAccountPresence((state) => state.customByUser);
  const myCustom = useAccountPresence((state) => state.myCustom);
  const roles = useSpaceRoles(spaceId);
  const spaceMemberAgents = useMemberAgents((state) => state.bySpace[spaceId]);
  const activeAgentsByUser = useMemo(() => {
    const memberAgents = memberAgentsIn(
      { bySpace: spaceMemberAgents ? { [spaceId]: spaceMemberAgents } : {} },
      spaceId,
    );
    const byUser = new Map<string, MemberAgentStatus[]>();
    for (const { userId, agent } of memberAgents) {
      if (agent.state === "resting") continue;
      const list = byUser.get(userId);
      if (list) list.push(agent);
      else byUser.set(userId, [agent]);
    }
    return byUser;
  }, [spaceMemberAgents, spaceId]);

  const visibleTo = props.visibleTo;
  const visiblePeople = useMemo(
    () => (people ?? []).filter((member) => !visibleTo || visibleTo(member)),
    [people, visibleTo],
  );

  const query = searchValue.trim().toLowerCase();

  const groups = useMemo(() => {
    const here = new Set((viewers ?? []).map((viewer) => viewer.user_id));
    if (props.currentUserId) here.add(props.currentUserId);
    const rows: Row[] = visiblePeople
      .filter((member) => !query || member.name.toLowerCase().includes(query))
      .map((member) => {
        const isMe = member.user_id === props.currentUserId;
        const account = accounts[member.user_id];
        const presence: MemberPresence = account
          ? account
          : here.has(member.user_id)
            ? "online"
            : "offline";
        const custom = isMe
          ? myCustom || customStatuses[member.user_id] || ""
          : customStatuses[member.user_id] || "";
        const line = presence === "offline" ? "" : custom;
        return { key: member.user_id, name: member.name, member, presence, line };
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
  }, [
    visiblePeople,
    query,
    viewers,
    props.currentUserId,
    accounts,
    customStatuses,
    myCustom,
    roles,
  ]);

  const header = (
    <MemberListHeader
      borderless
      count={people ? visiblePeople.length : undefined}
      searchOpen={searchOpen}
      searchValue={searchValue}
      onSearchOpenChange={setSearchOpen}
      onSearchChange={setSearchValue}
    />
  );

  if (!people && failed)
    return (
      <MemberList label="Members" header={header}>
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
    <MemberList label="Members" header={header} loading={!people}>
      {people && query && !groups.length ? (
        <EmptyState icon={Users} title="No matching members" />
      ) : (
        groups.map((group) => (
          <Fragment key={group.title}>
            <MemberGroupHeading title={group.title} count={group.rows.length} />
            {group.rows.map((item) => {
              const activeAgents =
                item.presence === "offline" ? [] : (activeAgentsByUser.get(item.key) ?? []);
              return (
                <Fragment key={item.key}>
                  <MemberItem
                    space={props.space}
                    member={item.member}
                    presence={item.presence}
                    line={item.line}
                    color={memberColor(item.member, roles)}
                    isMe={item.member.user_id === props.currentUserId}
                  />
                  {activeAgents.length > 0 ? (
                    <MemberAgents>
                      {activeAgents.map((agent) => (
                        <MemberAgentRow
                          key={agent.id}
                          face={<ChatAgentAvatar agentId={agent.id} name={agent.name} size="xs" />}
                          name={agent.name}
                          state={agent.state === "needs-you" ? "waiting" : "working"}
                          doing={doingLabel(agent.doing, agent.state) || undefined}
                        />
                      ))}
                    </MemberAgents>
                  ) : null}
                </Fragment>
              );
            })}
          </Fragment>
        ))
      )}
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
  const picture = useMemberPicture(
    props.member.user_id,
    props.member.avatar_version,
    props.member.portrait_slot,
  );
  const openPerson = usePersonOpener();
  const member = props.member;
  return (
    <MemberRolesMenu space={props.space} member={props.member}>
      <MemberRow
        avatar={
          <ChatAvatar
            id={props.member.user_id}
            name={props.member.name}
            src={picture ?? undefined}
            size="sm"
            outline={avatarOutline(props.member.avatar_decoration)}
          />
        }
        faceSize="sm"
        name={props.member.name}
        color={props.color}
        presence={props.presence === "offline" && props.isMe ? "online" : props.presence}
        line={props.line || undefined}
        onOpen={openPerson ? () => openPerson(member) : undefined}
      />
    </MemberRolesMenu>
  );
}
