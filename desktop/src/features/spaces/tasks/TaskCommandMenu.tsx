import {
  AlarmClock,
  Archive,
  ArchiveRestore,
  ArrowRightLeft,
  Ban,
  Bell,
  BellOff,
  Bot,
  Box,
  Check,
  CalendarClock,
  CalendarDays,
  ChartNoAxesColumn,
  CopyCheck,
  CopyPlus,
  Diamond,
  FileText,
  FolderPlus,
  GitBranch,
  Hash,
  Keyboard,
  Link2,
  ListFilter,
  OctagonAlert,
  Play,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  SquareTerminal,
  Star,
  StarOff,
  Tag,
  Trash2,
  Triangle,
  Type,
  UserRoundCheck,
} from "lucide-react";
import { useState } from "react";
import {
  CommandPalette,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandSeparator,
  DatePickerMenu,
  Dialog,
  DialogContent,
  DialogTitle,
  MenuIconSlot,
  OverflowFadeText,
  PriorityMark,
  Separator,
  TaskStatusMark,
  Text,
  type MenuIcon,
} from "@misty/ui";
import { TaskPersonFace } from "./TaskFace";
import { commandChoices } from "./TaskCommandChoices";
import { commandPlaces } from "./TaskCommandPlaces";
import type { CommandPage, TasksPageState } from "./use_tasks_page_state";
import type { TaskPageActions } from "./use_task_page_actions";
import { startOfProject } from "./NewProjectDialog";
import { taskBranch, taskLink, taskMarkdown } from "@misty/work/tasks/task_copy";
import { taskPrompt } from "@misty/work/tasks/task_prompt";
import type { SpaceTask, TaskChange } from "@misty/work/tasks/task_types";

interface Row {
  id: string;
  label: string;
  icon?: MenuIcon;
  keywords?: string[];
  checked?: boolean;
  onSelect(): void;
}

const searchWords: Record<Exclude<CommandPage, "due">, string> = {
  root: "Type a command…",
  status: "Change status…",
  priority: "Change priority…",
  assignee: "Assign to…",
  labels: "Change labels…",
  team: "Move to team…",
  project: "Add to project…",
  milestone: "Set milestone…",
  cycle: "Add to cycle…",
  estimate: "Set estimate…",
  remind: "Remind me…",
  duplicate: "Mark as a duplicate of…",
  blocked_by: "Mark as blocked by…",
  blocks: "Mark as blocking…",
  related: "Relate to…",
};

const same = <Value,>(values: Value[]) =>
  values.every((value) => value === values[0]) ? values[0] : undefined;

function Rows({ rows }: { rows: Row[] }) {
  if (!rows.length) return null;
  return (
    <CommandPaletteGroup>
      {rows.map((row) => (
        <CommandPaletteItem
          key={row.id}
          value={row.id}
          keywords={[row.label, ...(row.keywords ?? [])]}
          onSelect={row.onSelect}
        >
          <MenuIconSlot icon={row.icon} />
          <OverflowFadeText className="flex-1">{row.label}</OverflowFadeText>
          {row.checked ? <Check aria-label="Picked" /> : null}
        </CommandPaletteItem>
      ))}
    </CommandPaletteGroup>
  );
}

/**
 * Everything that can be done with the task in hand or with all the picked ones, and with the page,
 * by typing what to do. It can open right at one list, such as the statuses.
 */
export function TaskCommandMenu({
  s,
  a,
  start,
  onRun,
  onPlan,
  workspaceFor,
  onClose,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  start: CommandPage;
  onRun?(task: SpaceTask): void;
  onPlan?(task: SpaceTask): void;
  workspaceFor?(task: SpaceTask): { attached: boolean; onClick(): void } | undefined;
  onClose(): void;
}) {
  const [ids] = useState(() => (s.held.length ? s.held : a.targets).map((item) => item.id));
  const [page, setPage] = useState(start);
  const [query, setQuery] = useState("");
  const tasks = ids.flatMap((id) => s.findTask(id) ?? []);
  const [first] = tasks;
  const only = tasks.length === 1 ? first : undefined;
  const go = (next: CommandPage) => {
    setPage(next);
    setQuery("");
  };
  const close = (then: () => void) => () => {
    onClose();
    then();
  };
  const change = (changeOf: (task: SpaceTask) => TaskChange | undefined) =>
    a.changeTargets(tasks, changeOf);
  const has = (list: CommandPage) =>
    commandChoices({ page: list, tasks, s, a }).length > (list === "labels" ? 0 : 1);
  const listRow = (
    id: Exclude<CommandPage, "root">,
    label: string,
    icon: MenuIcon,
    keywords?: string[],
  ): Row => ({ id, label, icon, keywords, onSelect: () => go(id) });

  const choices = (): Row[] =>
    commandChoices({ page, tasks, s, a }).map(({ stays, onPick, ...row }) => ({
      ...row,
      onSelect: stays ? onPick : close(onPick),
    }));

  const changes: Row[] = first
    ? [
        listRow("status", "Change status…", <TaskStatusMark status={first.status} bare />),
        listRow("priority", "Change priority…", <PriorityMark priority={first.priority} bare />),
        listRow(
          "assignee",
          "Assign to…",
          <TaskPersonFace
            userId={first.assignee_user_id}
            people={s.people.everyone}
            size="glyph"
          />,
          ["assignee"],
        ),
        {
          id: "assign-me",
          label: "Assign to me",
          icon: UserRoundCheck,
          onSelect: close(() => change(() => ({ assignee_user_id: s.me }))),
        },
        ...(has("labels") ? [listRow("labels", "Change labels…", Tag)] : []),
        listRow("due", "Set due date…", CalendarDays),
        ...(has("project") ? [listRow("project", "Add to project…", Box)] : []),
        ...(has("milestone") ? [listRow("milestone", "Set milestone…", Diamond)] : []),
        ...(has("cycle") ? [listRow("cycle", "Add to cycle…", RefreshCw)] : []),
        ...(has("estimate") ? [listRow("estimate", "Set estimate…", Triangle)] : []),
        ...(has("team") ? [listRow("team", "Move to team…", ArrowRightLeft)] : []),
        listRow("remind", "Remind me…", AlarmClock, ["snooze", "later"]),
        ...(has("duplicate")
          ? [
              listRow("blocked_by", "Mark as blocked by…", Ban, ["blocker"]),
              listRow("blocks", "Mark as blocking…", OctagonAlert, ["blocker"]),
              listRow("related", "Relate to…", Link2),
              listRow("duplicate", "Mark as a duplicate of…", CopyCheck),
            ]
          : []),
      ]
    : [];
  const workspace = only && workspaceFor?.(only);
  const teamOf = (task: SpaceTask) => s.teams.find((item) => item.id === task.team_id);
  const managed = tasks.length > 0 && tasks.every((task) => task.can_manage);
  const archived = tasks.every((task) => task.archived_at);
  const followed = only ? s.work.subscriptions.includes(only.id) : false;
  const starred = only ? s.work.isFavorite("task", only.id) : false;
  const does: Row[] = [
    ...(only && onRun
      ? [{ id: "run", label: "Run in Work", icon: Play, onSelect: close(() => onRun(only)) }]
      : []),
    ...(workspace
      ? [
          {
            id: "workspace",
            label: workspace.attached ? "Open workspace" : "Start workspace",
            icon: SquareTerminal,
            onSelect: close(workspace.onClick),
          },
        ]
      : []),
    ...(only && onPlan
      ? [
          {
            id: "plan",
            label: "Plan time",
            icon: CalendarClock,
            keywords: ["calendar", "schedule"],
            onSelect: close(() => onPlan(only)),
          },
        ]
      : []),
    ...(first
      ? [
          {
            id: "copy-link",
            label: tasks.length > 1 ? "Copy links" : "Copy link",
            icon: Link2,
            onSelect: close(() =>
              a.copy(tasks.map(taskLink).join("\n"), tasks.length > 1 ? "Links" : "Link"),
            ),
          },
          {
            id: "copy-key",
            label: tasks.length > 1 ? "Copy keys" : "Copy key",
            icon: Hash,
            onSelect: close(() =>
              a.copy(tasks.map((task) => task.key).join(", "), tasks.length > 1 ? "Keys" : "Key"),
            ),
          },
          {
            id: "copy-title",
            label: tasks.length > 1 ? "Copy titles" : "Copy title",
            icon: Type,
            onSelect: close(() =>
              a.copy(
                tasks.map((task) => task.title).join("\n"),
                tasks.length > 1 ? "Titles" : "Title",
              ),
            ),
          },
          {
            id: "copy-branch",
            label: tasks.length > 1 ? "Copy branch names" : "Copy branch name",
            icon: GitBranch,
            onSelect: close(() =>
              a.copy(
                tasks.map(taskBranch).join("\n"),
                tasks.length > 1 ? "Branch names" : "Branch name",
              ),
            ),
          },
          {
            id: "copy-markdown",
            label: "Copy as Markdown",
            icon: FileText,
            onSelect: close(() => a.copy(tasks.map(taskMarkdown).join("\n\n"), "Markdown")),
          },
          {
            id: "copy-prompt",
            label: "Copy as a prompt for an agent",
            icon: Bot,
            onSelect: close(() =>
              a.copy(
                tasks.map((task) => taskPrompt(task, teamOf(task))).join("\n\n---\n\n"),
                "Prompt",
              ),
            ),
          },
        ]
      : []),
    ...(only
      ? [
          {
            id: "copy",
            label: "Duplicate",
            icon: CopyPlus,
            onSelect: close(() => a.duplicate(only)),
          },
          {
            id: "follow",
            label: followed ? "Unsubscribe" : "Subscribe",
            icon: followed ? BellOff : Bell,
            onSelect: close(() => void s.work.follow(only.id, !followed)),
          },
          {
            id: "star",
            label: starred ? "Remove from favorites" : "Add to favorites",
            icon: starred ? StarOff : Star,
            onSelect: close(() => s.work.toggleFavorite("task", only.id)),
          },
        ]
      : []),
    ...(managed
      ? [
          {
            id: "archive",
            label: archived ? "Restore" : "Archive",
            icon: archived ? ArchiveRestore : Archive,
            onSelect: close(() => void a.archive(tasks, !archived)),
          },
          { id: "delete", label: "Delete", icon: Trash2, onSelect: close(() => a.remove(tasks)) },
        ]
      : []),
  ];
  const places: Row[] = commandPlaces(s).map(({ onPick, ...row }) => ({
    ...row,
    onSelect: close(onPick),
  }));
  const pageRows: Row[] = [
    ...(s.mayAdd
      ? [{ id: "new-task", label: "New task", icon: Plus, onSelect: close(() => s.startTask()) }]
      : []),
    ...(s.maker
      ? [
          {
            id: "new-team",
            label: "New team",
            icon: FolderPlus,
            onSelect: close(() => s.setMakingTeam(true)),
          },
        ]
      : []),
    {
      id: "new-project",
      label: "New project",
      icon: Box,
      onSelect: close(() => s.setMakingProject(startOfProject(s))),
    },
    ...(s.listing
      ? [
          {
            id: "filter",
            label: "Filter",
            icon: ListFilter,
            onSelect: close(() => s.setFilterOpen(true)),
          },
          {
            id: "display",
            label: "Display options",
            icon: SlidersHorizontal,
            onSelect: close(() => s.setDisplayOpen(true)),
          },
          {
            id: "breakdown",
            label: s.breakdown ? "Hide breakdown" : "Show breakdown",
            icon: ChartNoAxesColumn,
            onSelect: close(() => s.setBreakdown(!s.breakdown)),
          },
        ]
      : []),
    {
      id: "keys",
      label: "Keyboard shortcuts",
      icon: Keyboard,
      onSelect: close(() => s.setShowingKeys(true)),
    },
    ...places,
  ];
  const about = only ? `${only.key} ${only.title}` : `${tasks.length} tasks`;
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent placement="top" aria-describedby={undefined}>
        <DialogTitle className="sr-only">Task commands</DialogTitle>
        {first ? (
          <div className="flex min-w-0 px-5 pt-4">
            <Text size="meta" tone="muted">
              {about}
            </Text>
          </div>
        ) : null}
        {page === "due" ? (
          <DatePickerMenu
            label="Due date"
            placeholder="Set due date…"
            value={same(tasks.map((task) => task.due_on)) ?? ""}
            onChange={(due_on) => {
              onClose();
              change(() => ({ due_on }));
            }}
          />
        ) : (
          <CommandPalette key={page} loop>
            <CommandPaletteInput
              autoFocus
              value={query}
              onValueChange={setQuery}
              placeholder={s.held.length ? "Pick a priority first…" : searchWords[page]}
              className="px-5 pt-3 pb-4"
              onKeyDown={(event) => {
                if (event.key !== "Backspace" || query || page === "root" || start !== "root")
                  return;
                event.preventDefault();
                go("root");
              }}
            />
            <Separator />
            <CommandPaletteList className="max-h-96 px-2 pt-1.5 pb-2">
              {page === "root" ? (
                <>
                  <Rows rows={changes} />
                  {first ? <CommandSeparator /> : null}
                  <Rows rows={does} />
                  {first ? <CommandSeparator /> : null}
                  <Rows rows={pageRows} />
                </>
              ) : (
                <Rows rows={choices()} />
              )}
            </CommandPaletteList>
          </CommandPalette>
        )}
      </DialogContent>
    </Dialog>
  );
}
