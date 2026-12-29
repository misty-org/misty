import { useMemo, useState } from "react";
import { PanelLeft } from "lucide-react";
import {
  EmptyState,
  FramedBar,
  FramedPage,
  IconButton,
  createUiMemory,
  notify,
  useTouch,
  type DayString,
} from "@misty/ui";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { useAuth } from "@/features/account";
import { CalendarPage, planTask, type CalendarTask } from "@/features/calendar";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { errorText } from "@/shared/lib/format";
import { TaskBeside } from "./TaskBeside";
import { useTasksData } from "./use_tasks";

const folded = createUiMemory<boolean>({
  scope: "calendar-sidebar-folded",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});
const everywhere = "calendar";
const dayOf = (date: string | undefined) => date?.slice(0, 10) as DayString | undefined;

/** The person's own calendar, with what is due in every Space they are in. */
export function EverySpaceCalendar() {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const touch = useTouch();
  const spaces = useSpacesStore((state) => state.spaces);
  const spaceIds = useMemo(() => spaces.map((space) => space.id), [spaces]);
  const data = useTasksData(spaceIds);
  const [open, setOpen] = useState<{ id: string; spaceId: string } | null>(null);
  const [sidebarHeader, setSidebarHeader] = useState<HTMLDivElement | null>(null);
  const [sidebar, setSidebar] = useState<HTMLDivElement | null>(null);
  const hidden = folded.useEntry(everywhere) ?? false;
  const toggle = () => folded.set(everywhere, (was = false) => !was);

  const placeOf = (task: SpaceTask) =>
    [
      data.teams.find((team) => team.id === task.team_id)?.name,
      spaces.length > 1 ? spaces.find((space) => space.id === task.space_id)?.name : undefined,
    ]
      .filter(Boolean)
      .join(", ");
  const tasks: CalendarTask[] = data.tasks.map((task) => ({
    id: task.id,
    key: task.key,
    title: task.title,
    place: placeOf(task),
    due: dayOf(task.due_on),
    start: dayOf(task.start_on),
    mine: task.assignee_user_id === me,
  }));
  const taskOf = (id: string) => data.tasks.find((task) => task.id === id);
  const openSpace = open ? spaces.find((space) => space.id === open.spaceId) : undefined;
  const close = () => setOpen(null);

  const page = (
    <CalendarPage
      toolbar={
        !touch && hidden
          ? [
              <FramedBar
                key="bar"
                aria-label="Calendar"
                start={
                  <IconButton label="Show sidebar" onClick={toggle}>
                    <PanelLeft />
                  </IconButton>
                }
              />,
            ]
          : undefined
      }
      sidebarHeaderSlot={touch || hidden ? null : sidebarHeader}
      sidebarSlot={touch || hidden ? null : sidebar}
      onShowSidebar={touch ? undefined : () => folded.set(everywhere, false)}
      tasks={tasks}
      spaces={spaces}
      openTaskId={open?.id ?? null}
      onOpenTask={(id) => {
        const task = id ? taskOf(id) : undefined;
        setOpen(task ? { id: task.id, spaceId: task.space_id } : null);
      }}
      onPlaceTask={async (id, { due, start }) => {
        const task = taskOf(id);
        if (task) await data.update(task, { due_on: due, ...(start ? { start_on: start } : {}) });
      }}
      onPlanTask={(id) => {
        const task = taskOf(id);
        if (task)
          void planTask(task).then(
            ({ when, undo }) =>
              notify({
                message: `Planned ${task.key} for ${when}`,
                action: { label: "Undo", onSelect: () => void undo() },
              }),
            (reason: unknown) => notify({ message: errorText(reason), tone: "error" }),
          );
      }}
      onDone={(message, undo) =>
        notify({
          message,
          action: {
            label: "Undo",
            onSelect: () =>
              void undo().catch((reason: unknown) =>
                notify({ message: errorText(reason), tone: "error" }),
              ),
          },
        })
      }
      end={
        open && openSpace
          ? {
              id: "task",
              label: "Resize task details",
              width: 480,
              minWidth: 340,
              narrow: "cover",
              onClose: close,
              content: (
                <TaskBeside key={openSpace.id} space={openSpace} taskId={open.id} onClose={close} />
              ),
            }
          : null
      }
    />
  );
  if (!spaces.length) return <EmptyState title="Join or create a Space to start" />;
  if (touch) return page;
  return (
    <FramedPage
      autoSaveId="calendar-places"
      start={{
        id: "places",
        label: "Resize the sidebar",
        width: 240,
        minWidth: 204,
        maxWidth: 340,
        keep: true,
        collapsed: hidden,
        header: (
          <FramedBar
            aria-label="Calendar"
            size="main"
            className="px-2"
            start={<div ref={setSidebarHeader} className="flex min-w-0 flex-1 items-center" />}
          >
            <IconButton label="Hide sidebar" onClick={toggle}>
              <PanelLeft />
            </IconButton>
          </FramedBar>
        ),
        content: (
          <div
            ref={setSidebar}
            className="flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto px-2 pt-2 pb-4"
          />
        ),
      }}
    >
      {page}
    </FramedPage>
  );
}
