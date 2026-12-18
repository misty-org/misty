import { useEffect, useMemo } from "react";
import { UnassignedFace, type AvatarSize } from "@misty/ui";
import { AgentAvatar, usePersonalAgentsStore } from "@/features/agents";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import type { AgentProfile } from "@/shared/schemas";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import type { SpaceMember } from "@/features/spaces/api/dto/member_types";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import type { SpaceTask } from "./task_types";

const noMembers: SpaceMember[] = [];

export function useTaskPeople(spaceId: string) {
  const members = useSpacesStore((state) => state.membersBySpace[spaceId] ?? noMembers);
  const loadMembers = useSpacesStore((state) => state.loadMembers);
  const allAgents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => {
    void loadMembers(spaceId);
  }, [loadMembers, spaceId]);
  const agents = useMemo(
    () => allAgents.filter((agent) => agent.space_id === spaceId),
    [allAgents, spaceId],
  );
  return { members, agents };
}

export type TaskPeople = ReturnType<typeof useTaskPeople>;

export function assigneeName(
  task: Pick<SpaceTask, "assignee_user_id" | "assignee_agent_id">,
  people: TaskPeople,
) {
  if (task.assignee_agent_id)
    return people.agents.find((agent) => agent.id === task.assignee_agent_id)?.name ?? "An agent";
  if (task.assignee_user_id)
    return (
      people.members.find((member) => member.user_id === task.assignee_user_id)?.name ?? "Someone"
    );
  return "";
}

function MemberTaskFace({ member, size }: { member: SpaceMember; size: AvatarSize }) {
  const picture = useMemberPicture(
    member.user_id,
    member.avatar_version ?? 0,
    member.portrait_slot,
  );
  return (
    <ChatAvatar
      id={member.user_id}
      name={member.name}
      size={size}
      src={picture ?? undefined}
      outline={avatarOutline(member.avatar_decoration)}
    />
  );
}

export function PersonOrAgentFace({
  userId,
  agentId,
  people,
  size = "xs",
}: {
  userId?: string;
  agentId?: string;
  people: TaskPeople;
  size?: AvatarSize;
}) {
  if (agentId) {
    const agent: AgentProfile | undefined = people.agents.find((item) => item.id === agentId);
    if (agent) return <AgentAvatar agent={agent} size={size} />;
    return <ChatAvatar id={agentId} name="Agent" size={size} />;
  }
  if (userId) {
    const member = people.members.find((item) => item.user_id === userId);
    if (member) return <MemberTaskFace member={member} size={size} />;
    return <ChatAvatar id={userId} name="Someone" size={size} />;
  }
  return <UnassignedFace size={size === "glyph" ? "glyph" : "xs"} />;
}

export function TaskFace({
  task,
  people,
  size = "xs",
}: {
  task: SpaceTask;
  people: TaskPeople;
  size?: AvatarSize;
}) {
  return (
    <PersonOrAgentFace
      userId={task.assignee_user_id}
      agentId={task.assignee_agent_id}
      people={people}
      size={size}
    />
  );
}
