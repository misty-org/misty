import { reschedule, spanWords, taskSpan } from "@misty/core/tasks/taskMoves";
import type { SpaceTask } from "@misty/core/tasks/taskTypes";
import {
  addDays,
  BottomSheet,
  Button,
  dayString,
  MonthGrid,
  TaskTimeline,
  type DayString,
  type ScheduledTask,
} from "@misty-ui/mobile";
import { useMemo, useState, type ReactElement } from "react";
import { View } from "react-native";
import { useChats } from "@/state/chatStore";
import { changeTask, useTasks } from "@/state/taskStore";
import type { TasksPage } from "./useTasksPage";

/** The open view's tasks that have days, as bars. */
function useScheduled({ viewed, display: { includeSubtasks } }: TasksPage) {
  const known = useTasks((state) => state.tasks);
  const people = useChats((state) => state.people);
  return useMemo(() => {
    const childrenOf = new Map<string, string[]>();
    if (!includeSubtasks)
      for (const { parent_task_id: parent, key, title } of known)
        if (parent) childrenOf.set(parent, [...(childrenOf.get(parent) ?? []), `${key} ${title}`]);
    return viewed.flatMap((task): ScheduledTask[] => {
      const span = task.archived_at ? undefined : taskSpan(task);
      if (!span) return [];
      const assignee = people.find((person) => person.id === task.assignee_user_id)?.name;
      return [
        {
          id: task.id,
          taskKey: task.key,
          title: task.title,
          status: task.status,
          start: span.from,
          end: span.to,
          children: childrenOf.get(task.id),
          detail: [spanWords(span), assignee].filter(Boolean).join(", "),
        },
      ];
    });
  }, [includeSubtasks, known, people, viewed]);
}

/** The open view's tasks over the weeks around today. */
export function SchedulePage({
  page,
  header,
  room,
}: {
  page: TasksPage;
  header: ReactElement;
  room: number;
}) {
  const items = useScheduled(page);
  const { viewed, picked } = page;
  const [from, setFrom] = useState<DayString>(() => dayString(addDays(new Date(), -14)));
  const [picking, setPicking] = useState(false);
  const [month, setMonth] = useState<DayString>(from);
  const order = () =>
    [...items]
      .sort((a, b) => a.start.localeCompare(b.start) || a.end.localeCompare(b.end))
      .flatMap((item): SpaceTask[] => viewed.filter((task) => task.id === item.id));
  const close = () => setPicking(false);
  return (
    <View className="flex-1">
      {header}
      <TaskTimeline
        from={from}
        onFromChange={setFrom}
        onPickFrom={() => {
          setMonth(from);
          setPicking(true);
        }}
        items={items}
        picked={picked}
        room={room}
        onOpen={(id) => {
          const task = viewed.find((item) => item.id === id);
          if (task) page.press(task, order());
        }}
        onHold={picked ? undefined : (id) => page.hold(id)}
        onChange={
          picked
            ? undefined
            : (id, start, end) => {
                const task = viewed.find((item) => item.id === id);
                if (task) changeTask(id, reschedule(task, start, end));
              }
        }
      />
      <BottomSheet
        open={picking}
        onClose={close}
        title="Start the timeline on"
        footer={
          <Button
            size="lg"
            variant="secondary"
            label="Cancel"
            onPress={close}
            className="mx-3 mt-2"
          />
        }
      >
        <MonthGrid
          month={month}
          onMonthChange={setMonth}
          value={from}
          onPick={(day) => {
            setFrom(day);
            close();
          }}
        />
      </BottomSheet>
    </View>
  );
}
