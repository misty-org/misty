import { useEffect, useMemo } from "react";
import { UnassignedFace, type AvatarSize } from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import type { SpaceMember } from "@misty/work/spaces/member_types";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import type { SpaceTask } from "@misty/work/tasks/task_types";

const noMembers: SpaceMember[] = [];

export function useTaskPeople(spaceId: string) {
  const members = useSpacesStore((state) => state.membersBySpace[spaceId] ?? noMembers);
  const loadMembers = useSpacesStore((state) => state.loadMembers);
  useEffect(() => {
    void loadMembers(spaceId);
  }, [loadMembers, spaceId]);
  return { members };
}

export type TaskPeople = ReturnType<typeof useTaskPeople>;

/** The people of several Spaces: everyone once, and each Space's own. */
export function useSpacesPeople(spaceIds: readonly string[]) {
  const membersBySpace = useSpacesStore((state) => state.membersBySpace);
  const loadMembers = useSpacesStore((state) => state.loadMembers);
  const joined = spaceIds.join(",");
  useEffect(() => {
    for (const spaceId of joined ? joined.split(",") : []) void loadMembers(spaceId);
  }, [loadMembers, joined]);
  return useMemo(() => {
    const bySpace = new Map(
      (joined ? joined.split(",") : []).map((spaceId): [string, TaskPeople] => [
        spaceId,
        { members: membersBySpace[spaceId] ?? noMembers },
      ]),
    );
    const everyone = new Map(
      [...bySpace.values()].flatMap(({ members }) =>
        members.map((member): [string, SpaceMember] => [member.user_id, member]),
      ),
    );
    return {
      everyone: { members: [...everyone.values()] },
      of: (spaceId: string) => bySpace.get(spaceId) ?? { members: noMembers },
    };
  }, [joined, membersBySpace]);
}

export type SpacesPeople = ReturnType<typeof useSpacesPeople>;

export function assigneeName(task: Pick<SpaceTask, "assignee_user_id">, people: TaskPeople) {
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

export function TaskPersonFace({
  userId,
  people,
  size = "xs",
}: {
  userId?: string;
  people: TaskPeople;
  size?: AvatarSize;
}) {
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
  return <TaskPersonFace userId={task.assignee_user_id} people={people} size={size} />;
}
