import type { ReactNode } from "react";
import { Box, ListTodo, Plus } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ListRow,
  MenuItem,
  MenuTrigger,
  PaneLoading,
  RowGroupSection,
  Tooltip,
} from "@misty/ui";
import { defaultProjectLook } from "@misty/work/tasks/project_lists";
import type { SavedView } from "@misty/work/tasks/project_types";
import { defaultDisplay } from "@misty/work/tasks/task_display";
import { noFilter } from "@misty/work/tasks/task_view";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { ViewMark } from "@/features/spaces/tasks/ToneIcon";
import { ViewMenuItems } from "@/features/spaces/tasks/ViewMenu";
import { lookConfig } from "@/features/spaces/tasks/task_display";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";

const kindNames: Record<SavedView["kind"], string> = { tasks: "Tasks", projects: "Projects" };

/** The saved views of the Space, or of one team: everyone's, then the person's own. */
export function ViewsPage({ s, lead }: { s: TasksPageState; lead?: ReactNode }) {
  const { work, team, people } = s;
  const views = team ? work.views.filter((view) => view.team_id === team.id) : work.views;
  const start = (kind: SavedView["kind"]) =>
    s.setMakingView({
      kind,
      name: "",
      teamId: team?.id,
      config:
        kind === "tasks"
          ? lookConfig({ display: defaultDisplay, filter: noFilter })
          : { ...defaultProjectLook },
    });
  const placeOf = (view: SavedView) => {
    const place =
      work.projects.find((item) => item.id === view.project_id) ??
      s.teams.find((item) => item.id === view.team_id) ??
      s.space;
    return `${kindNames[view.kind]} in ${place.name}`;
  };
  const section = (title: string, own: SavedView[]) =>
    own.length ? (
      <RowGroupSection title={title}>
        {own.map((view) => (
          <ListRow
            key={view.id}
            leading={<ViewMark view={view} />}
            label={view.name}
            description={view.description || placeOf(view)}
            onOpen={() => s.go({ kind: "view", id: view.id })}
            menu={<ViewMenuItems s={s} view={view} />}
            trailing={
              view.shared ? (
                <Tooltip
                  content={`Made by ${
                    people.everyone.members.find((item) => item.user_id === view.owner_user_id)
                      ?.name ?? "someone"
                  }`}
                >
                  <span className="flex">
                    <TaskPersonFace userId={view.owner_user_id} people={people.everyone} />
                  </span>
                </Tooltip>
              ) : undefined
            }
          />
        ))}
      </RowGroupSection>
    ) : null;
  return (
    <PlaceFrame
      label="Views"
      toolbar={[
        <TasksHeader key="header" s={s} lead={lead}>
          <DropdownMenu>
            <MenuTrigger icon={Plus} label="New view" value="New view" />
            <DropdownMenuContent align="end">
              <MenuItem icon={ListTodo} label="Of tasks" onSelect={() => start("tasks")} />
              <MenuItem icon={Box} label="Of projects" onSelect={() => start("projects")} />
            </DropdownMenuContent>
          </DropdownMenu>
        </TasksHeader>,
      ]}
    >
      {!work.viewsReady ? (
        <PaneLoading label="Loading views" />
      ) : views.length ? (
        <PlaceColumn>
          {section(
            "Shared",
            views.filter((view) => view.shared),
          )}
          {section(
            "Only you",
            views.filter((view) => !view.shared),
          )}
        </PlaceColumn>
      ) : (
        <EmptyState
          title="No views yet"
          explain
          line="A view keeps a filter and a layout, so everyone opens the same list. Make one here, or from any list with a filter on it."
          action={{ label: "New view", onClick: () => start("tasks") }}
        />
      )}
    </PlaceFrame>
  );
}
