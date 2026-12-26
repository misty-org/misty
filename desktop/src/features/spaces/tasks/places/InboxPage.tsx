import type { ReactNode } from "react";
import { AlarmClock, BellOff, CheckCheck, CircleDot, Mail, MailOpen, Trash2 } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  FramedPage,
  IconButton,
  ListRow,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  PaneLoading,
  RowGroupLabel,
  StateMark,
  useTouch,
} from "@misty/ui";
import { inboxNarrowed } from "@misty/work/tasks/inbox_look";
import { inboxLine, inboxTitle, inboxUnread } from "@misty/work/tasks/inbox_words";
import type { InboxItem } from "@misty/work/tasks/project_types";
import { who } from "@misty/work/tasks/task_activity";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { LaterMenuItems } from "@/features/spaces/tasks/TaskMenus";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { TaskPage, type TaskViewProps } from "@/features/spaces/tasks/TaskPanel";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { inboxActions, type InboxActions } from "@/features/spaces/tasks/inbox_actions";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { InboxTools } from "./InboxTools";
import { ProjectGlance } from "./ProjectGlance";

function ItemMenu({ s, inbox, item }: { s: TasksPageState; inbox: InboxActions; item: InboxItem }) {
  const taskId = item.task?.id;
  return (
    <>
      <MenuItem
        icon={item.read_at ? Mail : MailOpen}
        label={item.read_at ? "Mark as unread" : "Mark as read"}
        shortcut="U"
        onSelect={() => inbox.toggleRead(item)}
      />
      {item.snoozed_until && new Date(item.snoozed_until) > new Date() ? (
        <MenuItem icon={AlarmClock} label="Bring back now" onSelect={() => inbox.wake(item)} />
      ) : (
        <MenuSubmenu icon={AlarmClock} label="Snooze">
          <LaterMenuItems onPick={(until, words) => inbox.later(item, until, words)} />
        </MenuSubmenu>
      )}
      {taskId && s.work.subscriptions.includes(taskId) ? (
        <MenuItem
          icon={BellOff}
          label="Unsubscribe"
          shortcut="⇧S"
          onSelect={() => void s.work.follow(taskId, false)}
        />
      ) : null}
      <MenuSeparator />
      <MenuItem icon={Trash2} label="Delete" shortcut="⌫" onSelect={() => inbox.remove(item)} />
    </>
  );
}

/** What happened to the things the person follows, and the one they picked beside it. */
export function InboxPage({
  s,
  a,
  lead,
  viewProps,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  lead?: ReactNode;
  viewProps(task: SpaceTask): Omit<TaskViewProps, "onClose">;
}) {
  const touch = useTouch();
  const { work } = s;
  const inbox = inboxActions(s, a);
  const { items, snoozed, current, pick } = inbox;
  const people = s.people.everyone;
  const task = s.findTask(current?.task?.id ?? null);
  const project = current?.project_id
    ? work.projects.find((item) => item.id === current.project_id)
    : undefined;
  const row = (item: InboxItem) => (
    <ListRow
      key={item.id}
      leading={<TaskPersonFace userId={item.actor_user_id} people={people} size="sm" />}
      label={inboxTitle(item, work.projects)}
      description={inboxLine(item, who(people, item.actor_user_id))}
      badge={item.read_at ? undefined : <StateMark kind="unread" />}
      state={{ kind: "time", at: item.at }}
      selected={item.id === current?.id}
      onOpen={() => pick(item)}
      menuLabel={`Actions for ${inboxTitle(item, work.projects)}`}
      menu={<ItemMenu s={s} inbox={inbox} item={item} />}
      data-inbox-item={item.id}
    />
  );
  const list = () => {
    if (!work.inboxReady)
      return work.inboxError ? (
        <ErrorState
          title="The inbox couldn't load"
          action={{ label: "Try again", onClick: () => work.reload(["inbox"]) }}
        />
      ) : (
        <PaneLoading label="Loading the inbox" />
      );
    if (!items.length && !snoozed.length)
      return inboxNarrowed(s.inboxLook.look) ? (
        <EmptyState
          title="Nothing matches"
          action={{ label: "Clear filters", onClick: () => s.inboxLook.change({ only: {} }) }}
        />
      ) : (
        <EmptyState title="You're all caught up" />
      );
    return (
      <div className="grid min-h-0 flex-1 content-start gap-0.5 overflow-y-auto px-2 pb-6">
        {items.map(row)}
        {snoozed.length ? (
          <>
            <RowGroupLabel title="Snoozed" count={snoozed.length} />
            {snoozed.map(row)}
          </>
        ) : null}
      </div>
    );
  };
  const listHeader = (
    <TasksHeader
      s={s}
      lead={lead}
      menu={
        <>
          <MenuItem
            icon={CheckCheck}
            label="Mark all as read"
            shortcut="⌥U"
            disabled={!inboxUnread(inbox.whole ? work.inbox : items)}
            onSelect={inbox.readAll}
          />
          <MenuSeparator />
          <MenuItem
            icon={CircleDot}
            label="Delete what's read"
            shortcut="⇧⌫"
            disabled={!items.some((item) => item.read_at)}
            onSelect={() => inbox.clear(false)}
          />
          <MenuItem
            icon={Trash2}
            label={inbox.whole ? "Delete everything" : "Delete everything listed"}
            disabled={!items.length}
            onSelect={() => inbox.clear(true)}
          />
        </>
      }
    >
      <InboxTools s={s} projectOf={inbox.projectOf} />
    </TasksHeader>
  );
  const tools = current ? (
    <>
      <DropdownMenu open={s.snoozing} onOpenChange={s.setSnoozing}>
        <MenuTrigger iconOnly icon={AlarmClock} label="Snooze" shortcut="H" />
        <DropdownMenuContent align="end">
          <LaterMenuItems onPick={(until, words) => inbox.later(current, until, words)} />
        </DropdownMenuContent>
      </DropdownMenu>
      <IconButton label="Delete" shortcut="⌫" onClick={() => inbox.remove(current)}>
        <Trash2 />
      </IconButton>
    </>
  ) : null;
  const detail = () => {
    if (!current) return null;
    if (task)
      return (
        <TaskPage
          key={task.id}
          {...viewProps(task)}
          onStep={inbox.step}
          from="Inbox"
          bare={!touch}
          tools={tools}
          onClose={() => pick(undefined)}
          onBack={() => pick(undefined)}
          onTeam={(id) => s.go({ kind: "team", id })}
        />
      );
    if (project) return <ProjectGlance s={s} a={a} project={project} tools={tools} />;
    return current.task ? (
      <PaneLoading label="Loading task" />
    ) : (
      <EmptyState title="This isn't there anymore" />
    );
  };
  if (touch)
    return (
      detail() ?? (
        <FramedPage autoSaveId="tasks" toolbar={listHeader}>
          {list()}
        </FramedPage>
      )
    );
  return (
    <FramedPage
      autoSaveId="tasks-inbox"
      start={{
        id: "inbox",
        label: "Resize the inbox",
        width: 360,
        minWidth: 260,
        maxWidth: 520,
        keep: true,
        header: listHeader,
        content: list(),
      }}
    >
      {detail() ?? (
        <EmptyState
          title={items.length ? `${inboxUnread(work.inbox) || "No"} unread` : "Nothing to read"}
        />
      )}
    </FramedPage>
  );
}
