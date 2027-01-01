import { Archive, Plus } from "lucide-react";
import { Button, SectionHeading, TaskGroupCard, TaskRow } from "@misty-ui/desktop";
import { groupMark } from "./TaskIcons";
import { GroupNewTask, placesOf, rowOf, type TaskViewProps } from "./TaskRows";
import type { ShownGroup } from "./useTaskPageGroups";
import type { SpaceTask } from "@misty/core/tasks/taskTypes";

export function TaskList(props: TaskViewProps) {
  const { s, g, a, menu } = props;
  const { data, people, display, updateDisplay, openId, focusId } = s;
  const childrenOf = (parentId: string) =>
    s.allKnown.filter((task) => task.parent_task_id === parentId);
  // The room for the arrow is kept only where a task has something to unfold.
  const folds = g.ordered.some((task) => task.subtask_count > 0);

  const row = (task: SpaceTask, depth: number, path: string): React.ReactNode => {
    const kids = task.subtask_count ? childrenOf(task.id) : [];
    const open = kids.length > 0 && display.expanded.includes(task.id);
    return (
      <div key={`${path}${task.id}`} className="flex flex-col">
        <TaskRow
          {...rowOf(props, task)}
          depth={depth}
          foldGutter={folds}
          fold={
            kids.length && depth < 6
              ? {
                  open,
                  onToggle: () =>
                    updateDisplay({
                      expanded: open
                        ? display.expanded.filter((id) => id !== task.id)
                        : [...display.expanded, task.id],
                    }),
                }
              : undefined
          }
          selected={task.id === openId || task.id === focusId}
          onCheck={(event) => a.check(task, event)}
          {...placesOf(props, task)}
          menu={() => menu(task)}
          data-task-id={depth ? undefined : task.id}
        />
        {open ? kids.map((kid) => row(kid, depth + 1, `${path}${task.id}/`)) : null}
      </div>
    );
  };

  const setFolded = (group: ShownGroup, folded: boolean) =>
    updateDisplay({
      folded: folded
        ? [...display.folded, group.foldKey]
        : display.folded.filter((key) => key !== group.foldKey),
    });
  const actionOf = (group: ShownGroup) => {
    const old = group.kind === "done" ? group.tasks.filter((task) => task.can_manage) : [];
    if (old.length)
      return { label: "Archive these", icon: Archive, onSelect: () => void a.archive(old) };
    if (!a.presetOf(group)) return undefined;
    return {
      label: "New task",
      icon: Plus,
      onSelect: () => {
        if (g.isFolded(group)) setFolded(group, false);
        s.setAddingTo(group.key);
      },
    };
  };

  const headingOf = (group: ShownGroup) => (
    <SectionHeading
      as="h3"
      title={group.title}
      mark={groupMark(group, people.everyone, data.setups, s.placeProjects)}
      count={group.count}
      open={!g.isFolded(group)}
      onOpenChange={(next) => setFolded(group, !next)}
      action={actionOf(group)}
    />
  );

  return (
    <div className="flex w-full min-w-0 flex-col gap-1 px-(--ui-page-inset) pt-2 pb-16">
      {g.groups.map((group) => {
        const open = !g.isFolded(group);
        const tasksOf = (held: ShownGroup) => (
          <>
            {held.tasks.map((task) => row(task, 0, ""))}
            {s.addingTo === held.key ? <GroupNewTask s={s} a={a} group={held} /> : null}
          </>
        );
        return (
          <TaskGroupCard
            key={group.key}
            open={open}
            data-task-group={group.key}
            header={g.groupBy === "none" ? undefined : headingOf(group)}
          >
            {group.subs?.map((sub) => (
              <section key={sub.key} aria-label={sub.title} className="grid min-w-0 gap-0.5">
                {headingOf(sub)}
                {g.isFolded(sub) ? null : tasksOf(sub)}
              </section>
            ))}
            {group.subs ? (
              s.addingTo === group.key ? (
                <GroupNewTask s={s} a={a} group={group} />
              ) : null
            ) : (
              tasksOf(group)
            )}
            {group.more ? (
              <div className="px-2 py-1">
                <Button
                  variant="quiet"
                  size="sm"
                  onClick={() => void data.loadClosed(s.sources, true).catch(() => undefined)}
                >
                  Show more
                </Button>
              </div>
            ) : null}
          </TaskGroupCard>
        );
      })}
    </div>
  );
}
