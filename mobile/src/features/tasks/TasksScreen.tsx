import { isScheduled, selectView, viewListsFinished } from "@misty/core/tasks/taskDisplay";
import { taskListMarkdown } from "@misty/core/tasks/taskCopy";
import { columnGroups } from "@misty/core/tasks/taskGroups";
import { taskIsOpen, type SpaceTask } from "@misty/core/tasks/taskTypes";
import { filterCount, noFilter } from "@misty/core/tasks/taskView";
import {
  ActionSheet,
  ConfirmSheet,
  EmptyState,
  IconButton,
  Notice,
  PageTitle,
  PaneLoading,
  SearchField,
  useTabBarRoom,
  ViewTabs,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import * as Clipboard from "expo-clipboard";
import {
  Copy,
  Ellipsis,
  ListChecks,
  ListFilter,
  Settings2,
  SlidersHorizontal,
} from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useChats } from "@/state/chatStore";
import { changeTasks, isActive, useSpaceTeams, useTasks } from "@/state/taskStore";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { useBack } from "@/app/shell/back";
import type { PagesNavigation } from "@/app/shell/pages";
import { NewTaskSheet } from "./NewTaskSheet";
import { BoardPage } from "./page/BoardPage";
import { BulkBar } from "./page/BulkBar";
import { FilterSheet } from "./page/FilterSheet";
import { ListPage, useListGroups } from "./page/ListPage";
import { layoutIcons, NewViewSheet, ViewMenu } from "./page/PageSheets";
import { SchedulePage } from "./page/SchedulePage";
import { ScopeSheet } from "./page/ScopeSheet";
import { useShallow } from "zustand/react/shallow";
import { useTasksPage, useWasRead } from "./page/useTasksPage";
import { ViewSheet } from "./page/ViewSheet";
import { TaskActions } from "./TaskActions";

/** How tall the bar for picked tasks is over the tabs. */
const bulkRoom = 104;

/** The tasks of the open Space or of one of its teams, in views that each keep a layout and a filter. */
export function TasksScreen({
  shown,
  returns,
  onNew,
}: {
  /** Its tab is open. The page stays drawn behind the others. */ shown: boolean;
  returns: number;
  onNew: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const page = useTasksPage();
  const { scope, team, view, views, display, filter, viewed, picked, held } = page;
  const { ready, problem, setups, show, changeViews, setFilter, load, loadFinished } = useTasks(
    useShallow((state) => ({
      ready: state.ready,
      problem: state.problem,
      setups: state.setups,
      show: state.show,
      changeViews: state.changeViews,
      setFilter: state.setFilter,
      load: state.load,
      loadFinished: state.loadFinished,
    })),
  );
  const teams = useSpaceTeams();
  const heldTask = useTasks((state) => state.tasks.find((task) => task.id === held?.id));
  const spaceIds = useChats((state) => state.spaces.map((space) => space.id).join(" "));
  const grouped = useListGroups(page);
  const read = useWasRead();
  const [sheet, setSheet] = useState<"scope" | "view" | "filter" | "new-view" | "more">();
  const [menuOf, setMenuOf] = useState<string>();
  const [refreshing, setRefreshing] = useState(false);
  const [archiving, setArchiving] = useState<{ tasks: readonly SpaceTask[]; open: boolean }>();
  const close = () => setSheet(undefined);

  useEffect(() => void load(), [load, spaceIds]);
  // Everything but the list shows finished tasks among the others, so it needs them.
  const needsFinished =
    ready &&
    !read.finished &&
    (display.layout === "board"
      ? view.id !== "backlog"
      : display.layout !== "list" && viewListsFinished(view.id));
  useEffect(() => {
    if (needsFinished) void loadFinished();
  }, [loadFinished, needsFinished, scope]);
  const stopPicking = () => page.setPicked(undefined);
  useBack(shown && Boolean(picked), stopPicking);

  const refresh = () => {
    setRefreshing(true);
    void load().finally(() => setRefreshing(false));
  };
  const fields = team
    ? (page.setup?.fields ?? [])
    : setups.flatMap((setup) =>
        teams.some((item) => item.id === setup.team_id) ? setup.fields : [],
      );
  const narrowed = filterCount(filter) > 0;
  const active = teams.some(isActive);
  const title = team?.name ?? "Tasks";
  // One that was changed so it left the view, or deleted, isn't picked anymore.
  const chosen = picked ? page.inside.filter((task) => picked.includes(task.id)) : [];
  const room = useTabBarRoom() + (picked ? bulkRoom : 0);
  const pickable = viewed.filter(
    (task) => !task.archived_at && (display.layout !== "list" || taskIsOpen(task)),
  );
  const archiveAll = (tasks: readonly SpaceTask[]) => setArchiving({ tasks, open: true });

  const header = (
    <>
      <PageTitle
        title={title}
        onPress={() => setSheet("scope")}
        actions={
          <>
            <AgentRulesButton page="tasks" />
            {team ? (
              <IconButton
                label={`${team.name} preferences`}
                icon={Settings2}
                onPress={() => navigation.navigate("Team", { id: team.id })}
              />
            ) : null}
            <IconButton label="More" icon={Ellipsis} onPress={() => setSheet("more")} />
          </>
        }
      />
      <ViewTabs
        label="Views"
        tabs={views.map(({ id, name, layout }) => ({ id, label: name, icon: layoutIcons[layout] }))}
        value={view.id}
        onChange={(id) => {
          stopPicking();
          changeViews((now) => selectView(now, id));
        }}
        onOptions={setMenuOf}
        onAdd={() => setSheet("new-view")}
      />
      <View className="flex-row items-center gap-1.5 py-1 pr-2.5 pl-3">
        <SearchField
          label="Filter by keyword or by field"
          value={filter.query}
          onChangeText={(query) => setFilter({ ...filter, query })}
          maxLength={256}
          className="flex-1"
        />
        <IconButton
          label={narrowed ? `Filter, ${filterCount(filter)} on` : "Filter"}
          icon={ListFilter}
          active={narrowed}
          onPress={() => setSheet("filter")}
        />
        <IconButton label="View" icon={SlidersHorizontal} onPress={() => setSheet("view")} />
      </View>
      {problem && ready ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: refresh }}
          className="mx-3 mb-2"
        />
      ) : null}
    </>
  );
  const empty =
    narrowed || filter.query ? (
      <EmptyState
        title="No tasks match"
        action={{ label: "Clear filters", onPress: () => setFilter(noFilter) }}
      />
    ) : active ? (
      <EmptyState
        title={
          view.id === "mine"
            ? "Nothing on your plate"
            : view.id === "backlog"
              ? "Nothing in the backlog"
              : "No open tasks"
        }
        action={{ label: "New task", onPress: onNew }}
      />
    ) : (
      <EmptyState
        title="No teams yet"
        action={{ label: "New team", onPress: () => navigation.navigate("NewTeam") }}
      />
    );

  const body = () => {
    if (display.layout === "list" || !ready || !active)
      return (
        <ListPage
          page={page}
          grouped={grouped}
          header={header}
          empty={empty}
          returns={returns}
          refreshing={refreshing}
          onRefresh={refresh}
          onArchiveAll={archiveAll}
          room={room}
        />
      );
    if (isScheduled(display.layout))
      return <SchedulePage page={page} header={header} room={room} />;
    return (
      <View className="flex-1">
        {header}
        {needsFinished && !viewed.length ? (
          <PaneLoading label="Reading your tasks" />
        ) : (
          <BoardPage page={page} room={room} onArchiveAll={archiveAll} />
        )}
      </View>
    );
  };
  return (
    <>
      {body()}
      {picked ? (
        <BulkBar
          tasks={chosen}
          onPickAll={
            pickable.some((task) => !picked.includes(task.id))
              ? () => page.setPicked(pickable.map((task) => task.id))
              : undefined
          }
          onDone={stopPicking}
          bottom={room - bulkRoom - 9}
        />
      ) : null}
      <ScopeSheet
        open={sheet === "scope"}
        onClose={close}
        onPick={(next) => {
          stopPicking();
          show(next);
        }}
      />
      <ViewSheet open={sheet === "view"} fields={fields} onClose={close} />
      <FilterSheet open={sheet === "filter"} tasks={page.inside} fields={fields} onClose={close} />
      <NewViewSheet open={sheet === "new-view"} onClose={close} />
      <ViewMenu viewId={menuOf} onClose={() => setMenuOf(undefined)} />
      <ActionSheet
        open={sheet === "more"}
        onClose={close}
        label={title}
        rows={[
          { label: "Pick several", icon: ListChecks, onPress: () => page.setPicked([]) },
          {
            label: "Copy list as Markdown",
            icon: Copy,
            onPress: () =>
              void Clipboard.setStringAsync(
                taskListMarkdown(
                  title,
                  display.layout === "board"
                    ? columnGroups(
                        viewed.filter((task) => !task.archived_at),
                        page.setup,
                      )
                    : grouped.groups.filter((group) => group.read !== "archived"),
                ),
              ),
          },
        ]}
      />
      <ConfirmSheet
        open={Boolean(archiving?.open)}
        onClose={() => setArchiving((now) => now && { ...now, open: false })}
        title={`Archive ${archiving?.tasks.length ?? 0} completed ${archiving?.tasks.length === 1 ? "task" : "tasks"}?`}
        body="They leave the board and move to Archived at the foot of the list."
        confirm="Archive"
        onConfirm={() => changeTasks(archiving?.tasks ?? [], { archived: true })}
      />
      <NewTaskSheet
        open={Boolean(page.adding)}
        start={page.adding}
        onClose={() => page.add(undefined)}
      />
      {heldTask ? (
        <TaskActions
          task={heldTask}
          step={held?.step}
          fields={["status", "priority", "assignee", "labels", "start", "due", "team"]}
          listed={
            display.sort.field === "manual"
              ? viewed.filter(
                  (task) =>
                    task.team_id === heldTask.team_id &&
                    task.status === heldTask.status &&
                    task.column_id === heldTask.column_id,
                )
              : undefined
          }
          onPick={() => page.setPicked([heldTask.id])}
          onStep={(step) => page.setHeld({ id: heldTask.id, step })}
          onOpen={(id) => navigation.navigate("Task", { id, spaceId: heldTask.space_id })}
        />
      ) : null}
    </>
  );
}
