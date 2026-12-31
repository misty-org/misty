import { Archive, Plus } from "lucide-react";
import {
  Button,
  SectionHeading,
  TaskBoard,
  TaskBoardColumn,
  TaskBoardColumnHead,
  TaskBoardLane,
  TaskCard,
} from "@misty-ui/desktop";
import { groupMark } from "./TaskIcons";
import { GroupNewTask, placesOf, rowOf, type TaskViewProps } from "./TaskRows";
import type { ShownGroup } from "./useTaskPageGroups";
import { sortedBy } from "@misty/work/tasks/taskDisplay";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";

export function TaskBoardView(props: TaskViewProps) {
  const { s, g, a, menu } = props;
  const isShown = (group: ShownGroup) =>
    s.display.showEmpty || group.tasks.length > 0 || group.unread || s.addingTo === group.key;
  const shown = g.groups.filter(isShown);
  const empty = g.groups.filter((group) => !isShown(group));
  const showMore = () => void s.data.loadClosed(s.sources, true).catch(() => undefined);
  const footerOf = (group: ShownGroup) => {
    if (s.addingTo === group.key) return <GroupNewTask s={s} a={a} group={group} />;
    if (group.more)
      return (
        <Button variant="quiet" size="sm" onClick={showMore}>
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
  const markOf = (group: ShownGroup) =>
    groupMark(group, s.people.everyone, s.data.setups, s.placeProjects);
  const card = (task: SpaceTask) => (
    <TaskCard
      key={task.id}
      id={task.id}
      {...rowOf(props, task)}
      showStatus
      {...placesOf(props, task)}
      selected={task.id === (s.openId ?? s.focusId)}
      menu={() => menu(task)}
    />
  );
  const headOf = (group: ShownGroup) => {
    const old = group.kind === "done" ? group.tasks.filter((task) => task.can_manage) : [];
    return {
      id: group.key,
      status: group.kind,
      mark: group.kind ? undefined : markOf(group),
      title: group.title,
      count: group.count,
      onAdd: a.presetOf(group) ? () => s.setAddingTo(group.key) : undefined,
      action: old.length
        ? { label: "Archive these", icon: Archive, onSelect: () => void a.archive(old) }
        : undefined,
    };
  };
  if (g.lanes.length) {
    const { folded } = s.display;
    // A status that holds nothing is still a place to drop a card.
    const columns = g.groupBy === "status" ? g.groups : shown;
    return (
      <TaskBoard
        label={s.team?.name ?? "Tasks"}
        className="min-h-0 flex-1 px-2 pb-4"
        onMove={a.move}
        sortedBy={sortedBy(s.display.sort)}
        heads={columns.map((group) => (
          <TaskBoardColumnHead key={group.key} {...headOf(group)} onAdd={undefined} />
        ))}
      >
        {g.lanes.map((lane, at) => (
          <TaskBoardLane
            key={lane.key}
            title={lane.title}
            mark={markOf(lane)}
            count={lane.count}
            open={!g.isFolded(lane)}
            onOpenChange={(open) =>
              s.updateDisplay({
                folded: open
                  ? folded.filter((key) => key !== lane.foldKey)
                  : [...folded, lane.foldKey],
              })
            }
          >
            {columns.map((group) => {
              const cell = group.subs?.[at];
              return cell ? (
                <TaskBoardColumn
                  key={cell.key}
                  cell
                  id={cell.key}
                  title={`${lane.title}, ${group.title}`}
                  footer={footerOf(cell)}
                >
                  {cell.tasks.map(card)}
                </TaskBoardColumn>
              ) : null;
            })}
          </TaskBoardLane>
        ))}
        {columns.some((group) => group.more) ? (
          <div className="flex">
            <Button variant="quiet" size="sm" onClick={showMore}>
              Show more
            </Button>
          </div>
        ) : null}
      </TaskBoard>
    );
  }
  return (
    <TaskBoard
      label={s.team?.name ?? "Tasks"}
      className="min-h-0 flex-1 px-2 pb-4"
      onMove={a.move}
      sortedBy={sortedBy(s.display.sort)}
    >
      {shown.map((group) => (
        <TaskBoardColumn key={group.key} {...headOf(group)} footer={footerOf(group)}>
          {group.tasks.map(card)}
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
