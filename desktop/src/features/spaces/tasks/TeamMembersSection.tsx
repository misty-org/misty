import { useEffect, useState } from "react";
import { UserMinus } from "lucide-react";
import { IconButton, OptionSelect, SettingsRow, SettingsSection, notify } from "@misty-ui/desktop";
import { tasksAPI } from "./tasksApi";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import type { TeamMember, TeamRole, SpaceTeam } from "@misty/work/tasks/taskTypes";

const roleOptions = [
  { value: "admin", label: "Admin" },
  { value: "member", label: "Member" },
];

function failed(fallback: string) {
  return (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
}

export function TeamMembersSection({
  spaceId,
  team,
  people,
  me,
}: {
  spaceId: string;
  team: SpaceTeam;
  people: TaskPeople;
  me: string;
}) {
  const [members, setMembers] = useState<TeamMember[] | null>(null);
  const admin = team.role === "admin";
  useEffect(() => {
    let live = true;
    void tasksAPI
      .teamMembers(spaceId, team.id)
      .then(
        (answer) => live && setMembers(answer.members),
        failed("The team's members couldn't load."),
      );
    return () => {
      live = false;
    };
  }, [spaceId, team.id]);
  const nameOf = (userId: string) =>
    people.members.find((member) => member.user_id === userId)?.name ?? "Someone";
  const inTeam = new Set((members ?? []).map((member) => member.user_id));
  const addable = people.members
    .filter((member) => !inTeam.has(member.user_id))
    .map((member) => ({ value: member.user_id, label: member.name }));
  const setRole = (userId: string, role: TeamRole) =>
    void tasksAPI
      .setTeamMemberRole(spaceId, team.id, userId, role)
      .then((answer) => setMembers(answer.members), failed("The role couldn't change."));
  const add = (userId: string) =>
    void tasksAPI
      .addTeamMember(spaceId, team.id, userId)
      .then((answer) => setMembers(answer.members), failed("They couldn't be added."));
  const remove = (userId: string) =>
    void tasksAPI
      .removeTeamMember(spaceId, team.id, userId)
      .then(
        () => setMembers((now) => (now ?? []).filter((member) => member.user_id !== userId)),
        failed("They couldn't be removed."),
      );
  return (
    <SettingsSection title="Members">
      {(members ?? []).map((member) => (
        <SettingsRow
          key={member.user_id}
          label={member.user_id === me ? `${nameOf(member.user_id)} (you)` : nameOf(member.user_id)}
        >
          <span className="flex items-center gap-3">
            <TaskPersonFace userId={member.user_id} people={people} size="xs" />
            <OptionSelect
              value={member.role}
              disabled={!admin}
              options={roleOptions}
              onValueChange={(role) => setRole(member.user_id, role as TeamRole)}
            />
            {admin || member.user_id === me ? (
              <IconButton
                label={
                  member.user_id === me ? "Leave the team" : `Remove ${nameOf(member.user_id)}`
                }
                onClick={() => remove(member.user_id)}
              >
                <UserMinus />
              </IconButton>
            ) : null}
          </span>
        </SettingsRow>
      ))}
      {admin && addable.length ? (
        <SettingsRow label="Add someone from the Space">
          <OptionSelect
            value=""
            placeholder="Pick a person"
            options={addable}
            onValueChange={add}
          />
        </SettingsRow>
      ) : null}
    </SettingsSection>
  );
}
