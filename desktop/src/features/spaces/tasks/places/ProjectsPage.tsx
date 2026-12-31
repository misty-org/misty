import type { ReactNode } from "react";
import { Layers, Plus } from "lucide-react";
import { Button, ChoiceGroup, IconButton, SidewaysScroll } from "@misty-ui/desktop";
import { startOfProject } from "@/features/spaces/tasks/NewProjectDialog";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { ViewMenuItems } from "@/features/spaces/tasks/ViewMenu";
import { useProjectLook } from "@/features/spaces/tasks/useProjectLook";
import type { TaskPageActions } from "@/features/spaces/tasks/useTaskPageActions";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { PlaceBar, PlaceFrame } from "./PlaceFrame";
import { ProjectList } from "./ProjectList";
import { ProjectTools } from "./ProjectTools";

/** Every project of the Space or of one team, or those a saved view leaves. */
export function ProjectsPage({
  s,
  a,
  lead,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  lead?: ReactNode;
}) {
  const { scope, work, list, team } = s;
  const view = scope.kind === "view" ? list.view : undefined;
  const teamId = view ? view.team_id : team?.id;
  const state = useProjectLook(
    view ? `view:${view.id}` : `${s.place}:${teamId ?? "all"}`,
    work,
    view,
  );
  const projects = teamId
    ? work.projects.filter((project) => project.team_ids.includes(teamId))
    : work.projects;
  const views = work.views.filter(
    (item) => item.kind === "projects" && (item.team_id ?? undefined) === (teamId ?? undefined),
  );
  const saveView = () =>
    s.setMakingView({ kind: "projects", name: "", config: { ...state.look }, teamId });
  return (
    <PlaceFrame
      label="Projects"
      fill={state.look.layout !== "list"}
      toolbar={[
        <TasksHeader
          key="header"
          s={s}
          lead={lead}
          menu={view ? <ViewMenuItems s={s} view={view} /> : undefined}
        >
          <Button
            variant="primary"
            icon={Plus}
            onClick={() => s.setMakingProject(startOfProject(s))}
          >
            New project
          </Button>
        </TasksHeader>,
        <PlaceBar
          key="tools"
          start={
            <SidewaysScroll fade className="gap-1">
              {view ? null : (
                <ChoiceGroup
                  label="Views"
                  value="all"
                  onChange={(id) => {
                    if (id !== "all") s.go({ kind: "view", id });
                  }}
                  options={[
                    { value: "all", label: "All projects" },
                    ...views.map(({ id, name }) => ({ value: id, label: name })),
                  ]}
                />
              )}
              <IconButton label="New view" onClick={saveView}>
                <Layers />
              </IconButton>
            </SidewaysScroll>
          }
        >
          <ProjectTools s={s} state={state} />
        </PlaceBar>,
      ]}
    >
      <ProjectList s={s} a={a} projects={projects} look={state.look} />
    </PlaceFrame>
  );
}
