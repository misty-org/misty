import { useEffect } from "react";
import type { WorkbenchItem } from "@misty/ui";
import { LinkRepositoryDialog, NewTeamDialog } from "./NewTeamDialog";
import { NewProjectDialog } from "./NewProjectDialog";
import { NewTaskDialog } from "./NewTaskDialog";
import { TasksMigrationDialog } from "./TasksMigrationDialog";
import { TeamSettings } from "./TeamSettings";
import { TaskCommandMenu } from "./TaskCommandMenu";
import {
  cyclePlaces,
  everything,
  projectPlaces,
  teamPlaces,
  viewPlaces,
} from "./TaskCommandPlaces";
import { JumpDialog, TaskShortcutsDialog } from "./TaskShortcuts";
import { ViewDialog } from "./ViewDialog";
import { WorkDraftDialog } from "./WorkDraftDialog";
import { lastMadeIn } from "./task_scope";
import { tasksAPI } from "./tasks_api";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";
import { taskPrompt } from "@misty/work/tasks/task_prompt";
import type { SpaceTeam, SpaceTask } from "@misty/work/tasks/task_types";

const jumps = {
  team: { title: "Open a team", of: teamPlaces },
  project: { title: "Open a project", of: projectPlaces },
  view: { title: "Open a view", of: viewPlaces },
  cycle: { title: "Open a cycle", of: cyclePlaces },
};

/** Finds a task, a project, a view or a team of the Space by its name. */
function FindDialog({ s, a }: { s: TasksPageState; a: TaskPageActions }) {
  const { place } = s;
  const { loadClosed } = s.data;
  // What is finished can be looked for too.
  useEffect(() => {
    void loadClosed([{ spaceId: place, within: {} }]).catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [place]);
  return (
    <JumpDialog
      title="Find anything"
      choices={everything(s, (id) => a.openById(id))}
      onClose={() => s.setFinding(false)}
    />
  );
}

/** What opens over the Tasks page. */
export function TasksDialogs({
  s,
  a,
  canRun,
  workspaceOf,
  linking,
  onLinked,
  onLinkClosed,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  canRun: boolean;
  workspaceOf(task: SpaceTask): WorkbenchItem["workspace"];
  /** The team a repository is being linked to. */
  linking?: SpaceTeam;
  onLinked(): void;
  onLinkClosed(): void;
}) {
  const { data, people, team, teams, working, creating, go } = s;
  return (
    <>
      <TasksMigrationDialog s={s} />
      {linking?.can_manage ? (
        <LinkRepositoryDialog
          key={linking.id}
          spaceId={linking.space_id}
          team={linking}
          onClose={onLinkClosed}
          onLinked={onLinked}
        />
      ) : null}
      {s.scope.kind === "settings" && team ? (
        <TeamSettings
          spaceId={team.space_id}
          team={team}
          setup={s.setup}
          tasks={s.allKnown.filter((task) => task.team_id === team.id)}
          labels={data.labels.filter((label) => label.space_id === team.space_id)}
          onLabelMade={data.reloadLabels}
          people={people.of(team.space_id)}
          me={s.me}
          onDone={() => go({ kind: "team", id: team.id })}
          onDelete={() =>
            void s.confirm({
              title: `Delete ${team.name}?`,
              what: "The team and every task in it go for good.",
              onConfirm: async () => {
                await tasksAPI.deleteTeam(team.space_id, team.id);
                go({ kind: "teams" });
              },
            })
          }
        />
      ) : null}
      {creating ? (
        <NewTaskDialog
          start={creating}
          teams={teams}
          setups={data.setups}
          spaces={s.spaces}
          peopleOf={people.of}
          labels={data.labels}
          projects={s.work.projects}
          cycles={s.work.cycles}
          onLabelMade={data.reloadLabels}
          onClose={() => s.setCreating(null)}
          onMade={(task) => {
            data.place(task);
            lastMadeIn.set(s.place, () => task.team_id);
            s.setFocusId(task.id);
            a.madeNotice(task);
          }}
        />
      ) : null}
      {s.makingTeam && s.maker ? (
        <NewTeamDialog
          spaceId={s.place}
          onClose={() => s.setMakingTeam(false)}
          onCreated={(made) => {
            data.reloadTeams();
            go({ kind: "team", id: made.id });
          }}
        />
      ) : null}
      {s.makingProject ? <NewProjectDialog s={s} start={s.makingProject} /> : null}
      {s.makingView ? <ViewDialog s={s} start={s.makingView} /> : null}
      {working ? (
        <WorkDraftDialog
          spaceId={working.space_id}
          title={`Run ${working.key} in Work`}
          prompt={taskPrompt(
            working,
            teams.find((item) => item.id === working.team_id),
          )}
          onClose={() => s.setWorking(null)}
        />
      ) : null}
      {s.commanding ? (
        <TaskCommandMenu
          key={s.commanding}
          s={s}
          a={a}
          start={s.commanding}
          onRun={canRun ? s.setWorking : undefined}
          onPlan={a.plan}
          workspaceFor={workspaceOf}
          onClose={() => {
            s.setCommanding(null);
            s.setHeld([]);
          }}
        />
      ) : null}
      {s.showingKeys ? <TaskShortcutsDialog onClose={() => s.setShowingKeys(false)} /> : null}
      {s.jumping ? (
        <JumpDialog
          title={jumps[s.jumping].title}
          choices={jumps[s.jumping].of(s)}
          onClose={() => s.setJumping(null)}
        />
      ) : null}
      {s.finding ? <FindDialog s={s} a={a} /> : null}
      {s.dialog}
    </>
  );
}
