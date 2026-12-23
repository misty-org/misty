import { useEffect, useState } from "react";
import { UserMinus } from "lucide-react";
import { IconButton, OptionSelect, SettingsRow, SettingsSection, notify } from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import type { ProjectMember, ProjectRole, SpaceProject } from "@misty/work/tasks/task_types";

const roleOptions = [
  { value: "admin", label: "Admin" },
  { value: "member", label: "Member" },
];

function failed(fallback: string) {
  return (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
}

export function ProjectMembersSection({
  spaceId,
  project,
  people,
  me,
}: {
  spaceId: string;
  project: SpaceProject;
  people: TaskPeople;
  me: string;
}) {
  const [members, setMembers] = useState<ProjectMember[] | null>(null);
  const admin = project.role === "admin";
  useEffect(() => {
    let live = true;
    void tasksAPI
      .projectMembers(spaceId, project.id)
      .then(
        (answer) => live && setMembers(answer.members),
        failed("The project's members couldn't load."),
      );
    return () => {
      live = false;
    };
  }, [spaceId, project.id]);
  const nameOf = (userId: string) =>
    people.members.find((member) => member.user_id === userId)?.name ?? "Someone";
  const inProject = new Set((members ?? []).map((member) => member.user_id));
  const addable = people.members
    .filter((member) => !inProject.has(member.user_id))
    .map((member) => ({ value: member.user_id, label: member.name }));
  const setRole = (userId: string, role: ProjectRole) =>
    void tasksAPI
      .setProjectMemberRole(spaceId, project.id, userId, role)
      .then((answer) => setMembers(answer.members), failed("The role couldn't change."));
  const add = (userId: string) =>
    void tasksAPI
      .addProjectMember(spaceId, project.id, userId)
      .then((answer) => setMembers(answer.members), failed("They couldn't be added."));
  const remove = (userId: string) =>
    void tasksAPI
      .removeProjectMember(spaceId, project.id, userId)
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
              onValueChange={(role) => setRole(member.user_id, role as ProjectRole)}
            />
            {admin || member.user_id === me ? (
              <IconButton
                label={
                  member.user_id === me ? "Leave the project" : `Remove ${nameOf(member.user_id)}`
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
