import type { ReactNode } from "react";
import { Plus, SlidersHorizontal } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  createUiMemory,
  EmptyState,
  IconButton,
  ListRow,
  OptionSelect,
  PaneLoading,
  Popover,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
  RowGroupSection,
  SettingsRow,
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
import { PlaceBar, PlaceColumn, PlaceFrame } from "./PlaceFrame";

type ViewKind = SavedView["kind"];
type ViewOrder = "own" | "name" | "created" | "updated";

const orderNames: Record<ViewOrder, string> = {
  own: "Manual",
  name: "Name",
  created: "Created",
  updated: "Updated",
};
const isOrder = (value: unknown): value is ViewOrder =>
  typeof value === "string" && Object.hasOwn(orderNames, value);

/** Which views each place lists on this device, and in what order. */
const kept = createUiMemory<{ kind: ViewKind; order: ViewOrder }>({
  scope: "tasks-views-look",
  normalize: (stored) => {
    const { kind, order } = (stored ?? {}) as Record<string, unknown>;
    return {
      kind: kind === "projects" ? "projects" : "tasks",
      order: isOrder(order) ? order : "own",
    };
  },
});

const orders: Record<Exclude<ViewOrder, "own">, (a: SavedView, b: SavedView) => number> = {
  name: (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
  created: (a, b) => b.created_at.localeCompare(a.created_at),
  updated: (a, b) => b.updated_at.localeCompare(a.updated_at),
};

/** The saved views of the Space, or of one team: everyone's, then the person's own. */
export function ViewsPage({ s, lead }: { s: TasksPageState; lead?: ReactNode }) {
  const { work, team, people } = s;
  const key = `${s.place}:${team?.id ?? "all"}`;
  const { kind, order } = kept.useEntry(key) ?? { kind: "tasks", order: "own" };
  const change = (next: { kind?: ViewKind; order?: ViewOrder }) =>
    kept.set(key, () => ({ kind, order, ...next }));
  const own = work.views.filter(
    (view) => view.kind === kind && (!team || view.team_id === team.id),
  );
  const views = order === "own" ? own : own.toSorted(orders[order]);
  const start = () =>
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
    return `In ${place.name}`;
  };
  const section = (title: string, listed: SavedView[]) =>
    listed.length ? (
      <RowGroupSection title={title}>
        {listed.map((view) => (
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
          <Button variant="primary" icon={Plus} onClick={start}>
            New view
          </Button>
        </TasksHeader>,
        <PlaceBar
          key="tools"
          start={
            <ChoiceGroup
              label="Views of"
              value={kind}
              onChange={(next) => change({ kind: next })}
              options={[
                { value: "tasks", label: "Tasks" },
                { value: "projects", label: "Projects" },
              ]}
            />
          }
        >
          <Popover>
            <PopoverTrigger asChild>
              <IconButton label="Display" variant={order === "own" ? undefined : "secondary"}>
                <SlidersHorizontal />
              </IconButton>
            </PopoverTrigger>
            <PopoverContent aria-label="Display" align="end">
              <PopoverBody>
                <SettingsRow compact label="Ordering">
                  <OptionSelect
                    aria-label="Ordering"
                    value={order}
                    options={(Object.keys(orderNames) as ViewOrder[]).map((value) => ({
                      value,
                      label: orderNames[value],
                    }))}
                    onValueChange={(next) => change({ order: next as ViewOrder })}
                  />
                </SettingsRow>
              </PopoverBody>
            </PopoverContent>
          </Popover>
        </PlaceBar>,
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
          title={kind === "tasks" ? "No views of tasks yet" : "No views of projects yet"}
          explain
          line="A view keeps a filter and a layout, so everyone opens the same list. Make one here, or from any list with a filter on it."
          action={{ label: "New view", onClick: start }}
        />
      )}
    </PlaceFrame>
  );
}
