import { reschedule, shiftDates, spanWords, taskSpan } from "@misty/work/tasks/task_moves";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { addDays, BottomSheet, Button, dayString, MonthGrid, TaskCalendar, TaskTimeline, type DayString, type ScheduledTask } from "@misty/ui-native";
import { useMemo, useState, type ReactElement } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { changeTask, useTasks } from "@/model/task_store";
import { TaskItem } from "../TaskItem";
import type { TasksPage } from "./use_tasks_page";

/** The open view's tasks that have days, as bars. */
function useScheduled({ viewed, display: { includeSubtasks } }: TasksPage) {
  const known = useTasks((state) => state.tasks);
  const people = useChats((state) => state.people);
  return useMemo(() => {
    const childrenOf = new Map<string, string[]>();
    if (!includeSubtasks) for (const { parent_task_id: parent, key, title } of known) if (parent) childrenOf.set(parent, [...(childrenOf.get(parent) ?? []), `${key} ${title}`]);
    return viewed.flatMap((task): ScheduledTask[] => {
      const span = task.archived_at ? undefined : taskSpan(task);
      if (!span) return [];
      const assignee = people.find((person) => person.id === task.assignee_user_id)?.name;
      return [{ id: task.id, taskKey: task.key, title: task.title, status: task.status, start: span.from, end: span.to, children: childrenOf.get(task.id), detail: [spanWords(span), assignee].filter(Boolean).join(", ") }];
    });
  }, [includeSubtasks, known, people, viewed]);
}

type Props = { page: TasksPage; header: ReactElement; room: number };

/** The open view on a month, or over the weeks around today. */
export const SchedulePage = (props: Props) => (props.page.display.layout === "timeline" ? <OnTimeline {...props} /> : <OnCalendar {...props} />);

function OnCalendar({ page, header, room }: Props) {
  const items = useScheduled(page);
  const { viewed, display, picked } = page;
  const today = dayString(new Date());
  const [month, setMonth] = useState<DayString>(today);
  const [day, setDay] = useState<DayString>(today);
  const taskOf = (id: string) => viewed.find((task) => task.id === id);
  const order = () => items.flatMap((item) => (item.start <= day && item.end >= day ? (taskOf(item.id) ?? []) : []));
  return (
    <TaskCalendar
      header={header}
      month={month}
      onMonthChange={setMonth}
      day={day}
      onDayChange={setDay}
      items={items}
      weekStart={display.weekStart}
      lanes={display.showAllPerDay ? Infinity : 3}
      wrap={display.wrapTitles}
      room={room}
      renderTask={(id) => {
        const task = taskOf(id);
        if (!task) return null;
        const press = () => page.press(task, order());
        return picked ? (
          <TaskItem {...page.leftOut} task={task} checked={picked.includes(id)} onPress={press} />
        ) : (
          <TaskItem {...page.leftOut} task={task} onPress={press} onLongPress={() => page.hold(id)} onStatus={() => page.hold(id, "status")} accessibilityActions={[{ name: "more", label: "More" }]} onAccessibilityAction={() => page.hold(id)} />
        );
      }}
      onHold={picked ? undefined : (id) => page.hold(id)}
      onMove={
        picked
          ? undefined
          : (id, days) => {
              const task = taskOf(id);
              if (task) changeTask(id, shiftDates(task, days));
            }
      }
      onAddDay={(due_on) => page.add({ due_on })}
    />
  );
}

function OnTimeline({ page, header, room }: Props) {
  const items = useScheduled(page);
  const { viewed, picked } = page;
  const [from, setFrom] = useState<DayString>(() => dayString(addDays(new Date(), -14)));
  const [picking, setPicking] = useState(false);
  const [month, setMonth] = useState<DayString>(from);
  const order = () => [...items].sort((a, b) => a.start.localeCompare(b.start) || a.end.localeCompare(b.end)).flatMap((item): SpaceTask[] => viewed.filter((task) => task.id === item.id));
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
      <BottomSheet open={picking} onClose={close} title="Start the timeline on" footer={<Button size="lg" variant="secondary" label="Cancel" onPress={close} className="mx-3 mt-2" />}>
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
