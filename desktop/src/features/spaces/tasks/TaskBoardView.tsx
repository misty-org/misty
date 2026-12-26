import { Archive, Plus } from "lucide-react";
import { Button, SectionHeading, TaskBoard, TaskBoardColumn, TaskCard } from "@misty/ui";
import { groupMark } from "./TaskIcons";
import { GroupNewTask, placesOf, rowOf, type TaskViewProps } from "./TaskRows";
import type { ShownGroup } from "./use_task_page_groups";
import { sortedBy } from "@misty/work/tasks/task_display";

export function TaskBoardView(props: TaskViewProps) {
  const { s, g, a, menu } = props;
  const isShown = (group: ShownGroup) =>
    s.display.showEmpty || group.tasks.length > 0 || group.unread || s.addingTo === group.key;
  const shown = g.groups.filter(isShown);
  const empty = g.groups.filter((group) => !isShown(group));
  const footerOf = (group: ShownGroup) => {
    if (s.addingTo === group.key) return <GroupNewTask s={s} a={a} group={group} />;
    if (group.more)
      return (
        <Button
          variant="quiet"
          size="sm"
          onClick={() => void s.data.loadClosed(s.sources, true).catch(() => undefined)}
        >
          Show more
        </Button>
      );
    if (!a.presetOf(group)) return undefined;
    return (
      <Button variant="quiet" size="sm" icon={Plus} onClick={() => s.setAddingTo(group.key)}>
        New task
      </Button>
    );
  };
  const headOf = (group: ShownGroup) => {
    const old = group.kind === "done" ? group.tasks.filter((task) => task.can_manage) : [];
    return {
      id: group.key,
      status: group.kind,
      mark: group.kind
        ? undefined
        : groupMark(group, s.people.everyone, s.data.setups, s.placeProjects),
      title: group.title,
      count: group.count,
      onAdd: a.presetOf(group) ? () => s.setAddingTo(group.key) : undefined,
      action: old.length
        ? { label: "Archive these", icon: Archive, onSelect: () => void a.archive(old) }
        : undefined,
    };
  };
  return (
    <TaskBoard
      label={s.team?.name ?? "Tasks"}
      className="min-h-0 flex-1 px-2 pb-4"
      onMove={a.move}
      sortedBy={sortedBy(s.display.sort)}
    >
      {shown.map((group) => (
        <TaskBoardColumn key={group.key} {...headOf(group)} footer={footerOf(group)}>
          {group.tasks.map((task) => (
            <TaskCard
              key={task.id}
              id={task.id}
              {...rowOf(props, task)}
              showStatus
              {...placesOf(props, task)}
              selected={task.id === (s.openId ?? s.focusId)}
              menu={() => menu(task)}
            />
          ))}
        </TaskBoardColumn>
      ))}
      {empty.length ? (
        <div role="group" aria-label="Empty columns" className="flex min-w-0 flex-col gap-2">
          <SectionHeading title="Empty columns" as="h3" />
          {empty.map((group) => (
            <TaskBoardColumn key={group.key} folded {...headOf(group)} />
          ))}
        </div>
      ) : null}
    </TaskBoard>
  );
}
