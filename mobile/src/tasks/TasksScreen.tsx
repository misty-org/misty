import {
  BottomSheet,
  Button,
  EmptyState,
  Icon,
  IconButton,
  OptionRow,
  PageTitle,
  SectionHeading,
  SwipeRow,
  TaskGroupHeading,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Check, CircleUserRound, Ellipsis, FolderKanban, ListFilter, ListTodo, RotateCcw } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { FlatList, View, type FlatListInstance } from "react-native";
import { useChats } from "@/model/chat_store";
import { inScope, isOpen, noFilter, useTasks, type TaskScope } from "@/model/task_store";
import type { Task } from "@/model/task_types";
import type { PagesNavigation } from "@/shell/pages";
import { TaskFieldSheet, type TaskField } from "./TaskFieldSheet";
import { TaskItem } from "./TaskItem";
import { TaskViewSheet } from "./TaskViewSheet";
import { filterCount, foldedAtFirst, groupsOf, matches, type TaskGroup } from "./groups";

type Row = { type: "group"; id: string; group: TaskGroup } | { type: "task"; id: string; task: Task };

const menu: TaskField[] = ["status", "priority", "assignee", "labels", "due", "project"];

/** The person's tasks, everyone's, or one project's, under headings that fold. */
export function TasksScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { tasks, projects, scope, groupBy, filter, show, setFilter, update } = useTasks();
  const spaces = useChats((state) => state.spaces);
  const [folded, setFolded] = useState(foldedAtFirst);
  const [choosing, setChoosing] = useState(false);
  const [viewing, setViewing] = useState(false);
  const [held, setHeld] = useState<{ id: string; field?: TaskField | "menu" }>();
  const list = useRef<FlatListInstance>(null);
  const room = useTabBarRoom();

  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0 });
  }, [returns, scope]);

  const rows = useMemo(() => {
    const shown = tasks.filter((task) => inScope(task, scope) && matches(task, filter));
    return groupsOf(shown, groupBy, projects).flatMap((group): Row[] => [
      { type: "group", id: group.id, group },
      ...(folded.includes(group.id) ? [] : group.tasks.map((task): Row => ({ type: "task", id: task.id, task }))),
    ]);
  }, [filter, folded, groupBy, projects, scope, tasks]);

  const title = scope === "mine" ? "My tasks" : scope === "all" ? "All tasks" : (projects.find((project) => project.id === scope)?.name ?? "Tasks");
  const count = (of: TaskScope) => {
    const waiting = tasks.filter((task) => inScope(task, of) && isOpen(task) && !task.archived && task.status !== "backlog").length;
    return waiting ? String(waiting) : undefined;
  };
  const choice = (value: TaskScope, label: string, icon: typeof ListTodo) => (
    <OptionRow
      key={value}
      label={label}
      detail={count(value)}
      mark={<Icon icon={icon} color="cream-muted" />}
      selected={value === scope}
      onPress={() => {
        setChoosing(false);
        show(value);
      }}
    />
  );
  const heldTask = tasks.find((task) => task.id === held?.id);
  const filtered = filterCount(filter) > 0;
  return (
    <>
      <FlatList
        ref={list}
        data={rows}
        keyExtractor={(row) => `${row.type}-${row.id}`}
        initialNumToRender={16}
        className="flex-1"
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        ListHeaderComponent={
          <PageTitle
            title={title}
            onPress={() => setChoosing(true)}
            actions={<IconButton label="Group and filter" icon={ListFilter} active={filtered || groupBy !== "status"} onPress={() => setViewing(true)} />}
          />
        }
        ListEmptyComponent={
          filtered ? (
            <EmptyState title="No tasks match" action={{ label: "Clear filters", onPress: () => setFilter(noFilter) }} />
          ) : (
            <EmptyState title="No tasks here yet" action={{ label: "New task", onPress: onNew }} />
          )
        }
        renderItem={({ item }) => {
          if (item.type === "group") {
            const { id, title: name, tasks: inside } = item.group;
            const open = !folded.includes(id);
            return (
              <TaskGroupHeading
                title={name}
                count={inside.length}
                open={open}
                onToggle={() => setFolded(open ? [...folded, id] : folded.filter((each) => each !== id))}
              />
            );
          }
          const { task } = item;
          const open = isOpen(task);
          return (
            <SwipeRow
              actions={[
                { label: "More", icon: Ellipsis, onPress: () => setHeld({ id: task.id, field: "menu" }) },
                open
                  ? { label: "Done", icon: Check, onPress: () => update(task.id, { status: "done" }) }
                  : { label: "Reopen", icon: RotateCcw, onPress: () => update(task.id, { status: "todo" }) },
              ]}
            >
              {(rowActions) => (
                <TaskItem
                  {...rowActions}
                  task={task}
                  mine={scope === "mine"}
                  onPress={() => navigation.navigate("Task", { id: task.id })}
                  onLongPress={() => setHeld({ id: task.id, field: "menu" })}
                  onStatus={() => setHeld({ id: task.id, field: "status" })}
                />
              )}
            </SwipeRow>
          );
        }}
      />
      <BottomSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Show"
        footer={<Button size="lg" variant="secondary" label="Cancel" onPress={() => setChoosing(false)} className="mx-3 mt-2" />}
      >
        {choice("mine", "My tasks", CircleUserRound)}
        {choice("all", "All tasks", ListTodo)}
        {spaces.map((space) => {
          const inside = projects.filter((project) => project.spaceId === space.id);
          return inside.length ? (
            <View key={space.id}>
              <SectionHeading title={space.name} />
              {inside.map((project) => choice(project.id, project.name, FolderKanban))}
            </View>
          ) : null;
        })}
      </BottomSheet>
      <TaskViewSheet open={viewing} onClose={() => setViewing(false)} />
      {heldTask ? (
        <TaskFieldSheet
          field={held?.field}
          task={heldTask}
          menu={menu}
          onChange={(change) => update(heldTask.id, change)}
          onClose={() => setHeld({ id: heldTask.id })}
        />
      ) : null}
    </>
  );
}
