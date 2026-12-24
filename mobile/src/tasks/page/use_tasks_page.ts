import type { TaskDraft } from "@misty/work/tasks/task_draft";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { useNavigation } from "@react-navigation/native";
import { useDeferredValue, useMemo, useState } from "react";
import { useTasks, useScopedTasks, useTaskView, viewedTasks } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";
import type { TaskStep } from "../TaskActions";

/** What the tasks page shows and what can be done from any of its layouts. */
export function useTasksPage() {
  const navigation = useNavigation<PagesNavigation>();
  const { views, view, display, filter, scope, setup } = useTaskView();
  const inside = useScopedTasks();
  const project = useTasks((state) => state.projects.find((item) => item.id === scope));
  // Typing in the search comes first, and the list follows.
  const wanted = useDeferredValue(filter);
  const viewed = useMemo(() => viewedTasks(inside, wanted, display), [display, inside, wanted]);
  const [held, setHeld] = useState<{ id: string; step?: TaskStep }>();
  const [adding, setAdding] = useState<Partial<TaskDraft>>();
  /** Set while several are being picked. */
  const [picked, setPicked] = useState<string[]>();
  const pick = (id: string) => setPicked((now = []) => (now.includes(id) ? now.filter((item) => item !== id) : [...now, id]));
  return {
    views,
    view,
    display,
    filter,
    scope,
    setup,
    project,
    inside,
    viewed,
    held,
    hold: (id: string, step: TaskStep = "menu") => setHeld({ id, step }),
    setHeld,
    adding,
    /** Starts a task with what its place on the page says, such as its column. */
    add: setAdding,
    picked,
    setPicked,
    pick,
    /** Opens a task, or picks it while several are being picked. `order` is what comes before and after it. */
    press: (task: SpaceTask, order: readonly SpaceTask[]) => {
      if (picked) return pick(task.id);
      useTasks.getState().setOrder([...new Set(order.map((item) => item.id))]);
      navigation.navigate("Task", { id: task.id, spaceId: task.space_id });
    },
    leftOut: { hidden: display.hidden, hiddenFields: display.hiddenFields, mine: scope === "mine" },
  };
}

export type TasksPage = ReturnType<typeof useTasksPage>;

/** Whether finished or archived tasks of the open list were read. They are only read once someone looks. */
export function useWasRead() {
  const scope = useTasks((state) => state.scope);
  const finished = useTasks((state) => Object.keys(state.finished).some((key) => key.startsWith(`${scope}/`)));
  const archived = useTasks((state) => scope in state.archived);
  const more = useTasks((state) => Object.entries(state.finished).some(([key, page]) => key.startsWith(`${scope}/`) && page.next));
  return { finished, archived, more };
}
