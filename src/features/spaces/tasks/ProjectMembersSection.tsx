import { useEffect, useState } from "react";
import { UserMinus } from "lucide-react";
import { IconButton, Input, OptionSelect, SettingsRow, SettingsSection, Switch, notify } from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import type { ProjectMember, ProjectRole, ProjectRules, SpaceProject } from "./task_types";

const roleOptions = [
  { value: "admin", label: "Admin" },
  { value: "member", label: "Member" },
];

const approvalOptions = [0, 1, 2, 3].map((count) => ({
  value: String(count),
  label: count === 0 ? "None" : count === 1 ? "1 approval" : `${count} approvals`,
}));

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
  const [rules, setRules] = useState<ProjectRules | null>(null);
  const admin = project.role === "admin";
  useEffect(() => {
    let live = true;
    void tasksAPI.projectMembers(spaceId, project.id).then(
      (answer) => live && setMembers(answer.members),
      failed("The project's members couldn't load."),
    );
    void tasksAPI.projectRules(spaceId, project.id).then(
      (answer) => live && setRules(answer),
      failed("The project's rules couldn't load."),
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
    void tasksAPI.removeProjectMember(spaceId, project.id, userId).then(
      () => setMembers((now) => (now ?? []).filter((member) => member.user_id !== userId)),
      failed("They couldn't be removed."),
    );
  const saveRules = (next: ProjectRules) =>
    void tasksAPI
      .setProjectRules(spaceId, project.id, next)
      .then(setRules, failed("The rules couldn't change."));
  const saveMirror = (mirrorURL: string) =>
    void tasksAPI
      .setProjectMirror(spaceId, project.id, mirrorURL.trim())
      .then(setRules, failed("The mirror couldn't change."));
  return (
    <>
      <SettingsSection title="Members">
        {(members ?? []).map((member) => (
          <SettingsRow
            key={member.user_id}
            label={member.user_id === me ? `${nameOf(member.user_id)} (you)` : nameOf(member.user_id)}
          >
            <span className="flex items-center gap-3">
              <PersonOrAgentFace userId={member.user_id} people={people} size="xs" />
              <OptionSelect
                value={member.role}
                disabled={!admin}
                options={roleOptions}
                onValueChange={(role) => setRole(member.user_id, role as ProjectRole)}
              />
              {admin || member.user_id === me ? (
                <IconButton
                  label={member.user_id === me ? "Leave the project" : `Remove ${nameOf(member.user_id)}`}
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
            <OptionSelect value="" placeholder="Pick a person" options={addable} onValueChange={add} />
          </SettingsRow>
        ) : null}
      </SettingsSection>
      {rules ? (
        <SettingsSection title="Merging">
          <SettingsRow label="Approvals before merging into main">
            <OptionSelect
              value={String(rules.approvals_required)}
              disabled={!admin}
              options={approvalOptions}
              onValueChange={(count) => saveRules({ ...rules, approvals_required: Number(count) })}
            />
          </SettingsRow>
          <SettingsRow label="Members may merge" description="Otherwise only admins and the Space's moderators merge.">
            <Switch
              aria-label="Members may merge"
              disabled={!admin}
              checked={rules.members_may_merge}
              onCheckedChange={(members_may_merge) => saveRules({ ...rules, members_may_merge })}
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}
      {rules ? (
        <SettingsSection title="Mirror">
          <SettingsRow
            label="Mirror address"
            description="Members push main and their own branches here from their own computers, with their own Git sign-in."
          >
            <Input
              aria-label="Mirror address"
              key={rules.mirror_url}
              className="w-80 max-w-full"
              defaultValue={rules.mirror_url}
              placeholder="https://github.com/you/project.git"
              disabled={!admin}
              onBlur={(event) => {
                if (event.currentTarget.value.trim() !== rules.mirror_url) saveMirror(event.currentTarget.value);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.currentTarget.blur();
                } else if (event.key === "Escape") {
                  event.currentTarget.value = rules.mirror_url;
                  event.currentTarget.blur();
                }
              }}
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}
    </>
  );
}
