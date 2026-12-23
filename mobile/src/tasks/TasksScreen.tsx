import { taskGroups, type TaskGroup } from "@misty/work/tasks/task_groups";
import { taskIsOpen, type SpaceTask } from "@misty/work/tasks/task_types";
import { filterCount, noFilter } from "@misty/work/tasks/task_view";
import { BottomSheet, Button, EmptyState, Icon, IconButton, Notice, OptionRow, PageTitle, PaneLoading, SectionHeading, SwipeRow, TaskGroupHeading, useTabBarRoom } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Check, CircleUserRound, Ellipsis, FolderCog, ListFilter, ListTodo, Plus, RotateCcw, Settings2 } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { FlatList, RefreshControl, View, type FlatListInstance } from "react-native";
import { useChats } from "@/model/chat_store";
import { changeTask, inScope, isActive, useListedTasks, useSetup, useTasks, type TaskScope } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";
import { ProjectMark } from "./ProjectMark";
import { TaskActions, type TaskStep } from "./TaskActions";
import { TaskItem } from "./TaskItem";
import { TaskViewSheet } from "./TaskViewSheet";

type Row = { type: "group"; id: string; group: TaskGroup; open: boolean } | { type: "task"; id: string; task: SpaceTask } | { type: "more" | "wait"; id: string };

/** The person's tasks, everyone's, or one project's, under headings that fold. */
export function TasksScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { ready, problem, tasks, projects, finished, archived, scope, groupBy, filter, sort, show, setFilter, load, loadFinished, loadArchived } = useTasks();
  const listed = useListedTasks();
  const setup = useSetup(scope);
  const project = projects.find((item) => item.id === scope);
  const spaces = useChats((state) => state.spaces);
  const spaceIds = spaces.map((space) => space.id).join(" ");
  // Finished and archived work starts folded, so only what was turned the other way is kept.
  const [turned, setTurned] = useState<string[]>([]);
  const [choosing, setChoosing] = useState(false);
  const [viewing, setViewing] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [held, setHeld] = useState<{ id: string; step?: TaskStep }>();
  const list = useRef<FlatListInstance>(null);
  const room = useTabBarRoom();
  const filtered = filterCount(filter) > 0;

  useEffect(() => void load(), [load, spaceIds]);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0 });
  }, [returns, scope]);

  const active = useMemo(() => projects.filter(isActive), [projects]);
  const isRead = (read: TaskGroup["read"]) => (read === "archived" ? scope in archived : Object.keys(finished).some((key) => key.startsWith(`${scope}/`)));
  const more = Object.entries(finished).some(([key, page]) => key.startsWith(`${scope}/`) && page.next);
  const groups = taskGroups(listed, groupBy, active, setup);
  const waits = (group: TaskGroup) => Boolean(group.read) && !isRead(group.read);
  // A heading with nothing under it is left out, unless what it holds was never asked for.
  const shown = groups.filter((group) => group.tasks.length || waits(group));
  const lastFinished = shown.findLast((group) => group.read === "finished" && turned.includes(group.key))?.key;
  const rows = shown.flatMap((group): Row[] => {
    const open = turned.includes(group.key) === Boolean(group.read);
    const heading: Row = { type: "group", id: group.key, group, open };
    if (!open) return [heading];
    return [
      heading,
      ...group.tasks.map((task): Row => ({ type: "task", id: task.id, task })),
      ...(waits(group) && !problem ? [{ type: "wait" as const, id: `${group.key}/wait` }] : more && group.key === lastFinished ? [{ type: "more" as const, id: `${group.key}/more` }] : []),
    ];
  });
  const empty = !groups.some((group) => group.tasks.length);

  const turn = (group: TaskGroup) => {
    const opening = !turned.includes(group.key);
    setTurned(opening ? [...turned, group.key] : turned.filter((key) => key !== group.key));
    if (opening && waits(group)) void (group.read === "archived" ? loadArchived() : loadFinished());
  };
  const refresh = () => {
    setRefreshing(true);
    void load().finally(() => setRefreshing(false));
  };
  const title = scope === "mine" ? "My tasks" : scope === "all" ? "All tasks" : (project?.name ?? "Tasks");
  const count = (of: TaskScope) => {
    const waiting = tasks.filter((task) => inScope(task, of) && taskIsOpen(task) && !task.archived_at && task.status !== "backlog").length;
    return waiting ? String(waiting) : undefined;
  };
  const choice = (value: TaskScope, label: string, mark: ReactNode) => (
    <OptionRow
      key={value}
      label={label}
      detail={count(value)}
      mark={mark}
      selected={value === scope}
      onPress={() => {
        setChoosing(false);
        setTurned([]);
        show(value);
      }}
    />
  );
  const go = (page: "Projects" | "NewProject") => {
    setChoosing(false);
    navigation.navigate(page);
  };
  const heldTask = tasks.find((task) => task.id === held?.id);
  const open = (task: SpaceTask) => navigation.navigate("Task", { id: task.id, spaceId: task.space_id });
  return (
    <>
      <FlatList
        ref={list}
        data={ready ? rows : []}
        keyExtractor={(row) => `${row.type}-${row.id}`}
        initialNumToRender={16}
        className="flex-1"
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} />}
        ListHeaderComponent={
          <>
            <PageTitle
              title={title}
              onPress={() => setChoosing(true)}
              actions={
                <>
                  {project ? <IconButton label={`${project.name} preferences`} icon={Settings2} onPress={() => navigation.navigate("Project", { id: project.id })} /> : null}
                  <IconButton label="Group, sort and filter" icon={ListFilter} active={filtered || groupBy !== "status" || sort.field !== "manual"} onPress={() => setViewing(true)} />
                </>
              }
            />
            {problem && ready ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: refresh }} className="mx-3 mb-2" /> : null}
            {ready && empty ? (
              filtered ? (
                <EmptyState title="No tasks match" action={{ label: "Clear filters", onPress: () => setFilter(noFilter) }} />
              ) : active.length ? (
                <EmptyState title="No tasks here yet" action={{ label: "New task", onPress: onNew }} />
              ) : (
                <EmptyState title="No projects yet" action={{ label: "New project", onPress: () => go("NewProject") }} />
              )
            ) : null}
          </>
        }
        ListEmptyComponent={ready ? undefined : <PaneLoading label="Reading your tasks" problem={problem} onRetry={() => void load()} />}
        renderItem={({ item }) => {
          if (item.type === "wait") return <PaneLoading label="Reading them" />;
          if (item.type === "more") return <Button variant="quiet" label="Show more" className="mx-3 my-1 self-start" onPress={() => void loadFinished(true)} />;
          if (item.type === "group") return <TaskGroupHeading title={item.group.title} count={waits(item.group) ? undefined : item.group.tasks.length} open={item.open} onToggle={() => turn(item.group)} />;
          const { task } = item;
          return (
            <SwipeRow
              actions={[
                { label: "More", icon: Ellipsis, onPress: () => setHeld({ id: task.id, step: "menu" }) },
                taskIsOpen(task)
                  ? { label: "Done", icon: Check, onPress: () => changeTask(task.id, { status: "done" }) }
                  : { label: "Reopen", icon: RotateCcw, onPress: () => changeTask(task.id, { status: "todo" }) },
              ]}
            >
              {(rowActions) => (
                <TaskItem {...rowActions} task={task} mine={scope === "mine"} onPress={() => open(task)} onLongPress={() => setHeld({ id: task.id, step: "menu" })} onStatus={() => setHeld({ id: task.id, step: "status" })} />
              )}
            </SwipeRow>
          );
        }}
      />
      <BottomSheet open={choosing} onClose={() => setChoosing(false)} label="Show" footer={<Button size="lg" variant="secondary" label="Cancel" onPress={() => setChoosing(false)} className="mx-3 mt-2" />}>
        {choice("mine", "My tasks", <Icon icon={CircleUserRound} color="cream-muted" />)}
        {choice("all", "All tasks", <Icon icon={ListTodo} color="cream-muted" />)}
        {spaces.map((space) => {
          const inside = active.filter((item) => item.space_id === space.id);
          return inside.length ? (
            <View key={space.id}>
              <SectionHeading title={space.name} />
              {inside.map((item) => choice(item.id, item.name, <ProjectMark id={item.id} />))}
            </View>
          ) : null;
        })}
        <SectionHeading title="Projects" />
        <OptionRow label="New project" mark={<Icon icon={Plus} color="cream-muted" />} onPress={() => go("NewProject")} />
        <OptionRow label="Manage projects" mark={<Icon icon={FolderCog} color="cream-muted" />} onPress={() => go("Projects")} />
      </BottomSheet>
      <TaskViewSheet open={viewing} onClose={() => setViewing(false)} />
      {heldTask ? (
        <TaskActions
          task={heldTask}
          step={held?.step}
          fields={["status", "priority", "assignee", "labels", "due", "project"]}
          onStep={(step) => setHeld({ id: heldTask.id, step })}
          onOpen={(id) => navigation.navigate("Task", { id, spaceId: heldTask.space_id })}
        />
      ) : null}
    </>
  );
}
