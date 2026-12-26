import {
  ArrowLeft,
  ChevronDown,
  ChevronUp,
  Hash,
  Link2,
  Maximize2,
  MoreHorizontal,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  CopyButton,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  FramedPage,
  IconButton,
  MenuTrigger,
  TaskStatusMark,
  PaneLoading,
  PathLine,
  SidePanel,
  SidePanelHeader,
  useTouch,
  type PathLineSegment,
} from "@misty/ui";
import { teamIcon } from "./TeamPicker";
import { type TaskPeople } from "./TaskFace";
import { TaskProperties } from "./TaskProperties";
import type { SpaceProject, TeamCycle } from "@misty/work/tasks/project_types";
import type { KnownTask } from "./task_editor_extensions";
import type {
  TeamSetup,
  SpaceTeam,
  SpaceTask,
  TaskChange,
  TaskLabel,
  TaskRelationKind,
} from "@misty/work/tasks/task_types";
import { useTaskDetail, useTaskKeys } from "./use_task_panel";
import { TaskWork } from "./TaskWork";

export interface TaskViewProps {
  spaceId: string;
  task: SpaceTask;
  teams: SpaceTeam[];
  setups: TeamSetup[];
  people: TaskPeople;
  labels: TaskLabel[];
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  /** Whether the person hears about it. */
  followed: boolean;
  onFollow(followed: boolean): void;
  onDuplicateOf(task: SpaceTask, other: SpaceTask): void;
  onRemind(task: SpaceTask, until: Date, words: string): void;
  me: string;
  candidates: SpaceTask[];
  onUpdate(task: SpaceTask, change: TaskChange): Promise<SpaceTask>;
  onClose(): void;
  onStep(direction: -1 | 1): void;
  onOpenTask(taskId: string): void;
  onOpenPage?(task: SpaceTask): void;
  onCreateSubtask(parent: SpaceTask, title: string): Promise<SpaceTask>;
  onMove(task: SpaceTask, teamId: string): void;
  onDelete(task: SpaceTask): void;
  onCopy(text: string, what: string): void;
  linkOf(task: SpaceTask): string;
  taskKeys(): Map<string, KnownTask>;
  onLabelMade(): void;
  menu(task: SpaceTask): React.ReactNode;
}

function TaskMore({ props, current }: { props: TaskViewProps; current: SpaceTask }) {
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
      <DropdownMenuContent align="end">{props.menu(current)}</DropdownMenuContent>
    </DropdownMenu>
  );
}

export function TaskPanel(props: TaskViewProps) {
  const { detail, failed, load } = useTaskDetail(props.spaceId, props.task.id);
  const [picker, setPicker] = useState<TaskRelationKind | "parent" | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [addingSubtask, setAddingSubtask] = useState(false);
  const title = useRef<HTMLTextAreaElement>(null);
  const current = detail ? { ...detail.task, ...props.task } : props.task;
  const onKeyDown = useTaskKeys(
    props,
    current,
    detail,
    title,
    setPicker,
    setAddingLink,
    setAddingSubtask,
  );
  return (
    <SidePanel label={`${current.key} ${current.title}`} name={current.key} onClose={props.onClose}>
      <SidePanelHeader>
        <div className="flex items-center gap-0.5">
          <IconButton label="Previous task" shortcut="K" onClick={() => props.onStep(-1)}>
            <ChevronUp />
          </IconButton>
          <IconButton label="Next task" shortcut="J" onClick={() => props.onStep(1)}>
            <ChevronDown />
          </IconButton>
          <CopyButton label="Copy key" value={current.key} />
          {props.onOpenPage ? (
            <IconButton label="Open as page" onClick={() => props.onOpenPage?.(current)}>
              <Maximize2 />
            </IconButton>
          ) : null}
          <TaskMore props={props} current={current} />
        </div>
      </SidePanelHeader>
      <div className="relative flex min-h-0 flex-1 flex-col" data-task-view onKeyDown={onKeyDown}>
        {!detail ? (
          <PaneLoading
            label="Loading task"
            error={failed ? "This task couldn't load." : undefined}
            onRetry={load}
          />
        ) : (
          <div className="misty-scrollbar-rounded min-h-0 flex-1 overflow-y-auto">
            <TaskWork
              props={props}
              detail={detail}
              current={current}
              layout="panel"
              title={title}
              picker={picker}
              setPicker={setPicker}
              addingLink={addingLink}
              setAddingLink={setAddingLink}
              addingSubtask={addingSubtask}
              setAddingSubtask={setAddingSubtask}
              load={load}
            />
          </div>
        )}
      </div>
    </SidePanel>
  );
}

export function TaskPage({
  onBack,
  onTeam,
  from,
  lead,
  tools,
  bare = false,
  ...props
}: TaskViewProps & {
  onBack(): void;
  onTeam(teamId: string): void;
  /** The list it was opened from, by its name. */
  from: string;
  /** What stands before that name, as in the list's own header. */
  lead?: React.ReactNode;
  /** What else can be done with it where it is shown, such as putting it off in the inbox. */
  tools?: React.ReactNode;
  /** The list stands beside it, so its name and the way back to it are left out. */
  bare?: boolean;
}) {
  const touch = useTouch();
  const { detail, failed, load } = useTaskDetail(props.spaceId, props.task.id);
  const [picker, setPicker] = useState<TaskRelationKind | "parent" | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [addingSubtask, setAddingSubtask] = useState(false);
  const title = useRef<HTMLTextAreaElement>(null);
  const main = useRef<HTMLElement>(null);
  // Its keys work from the start, without a click into it first.
  useEffect(() => {
    if (!touch) main.current?.focus({ preventScroll: true });
  }, [touch, props.task.id]);
  const current = detail ? { ...detail.task, ...props.task } : props.task;
  const onKeyDown = useTaskKeys(
    props,
    current,
    detail,
    title,
    setPicker,
    setAddingLink,
    setAddingSubtask,
  );
  const team = props.teams.find((item) => item.id === current.team_id);
  const trail: PathLineSegment[] = [
    ...(touch || bare ? [] : [{ id: "from", label: from, onSelect: onBack }]),
    ...(team && team.name !== from
      ? [
          {
            id: "team",
            icon: teamIcon(props.setups, team.id),
            label: team.name,
            onSelect: () => onTeam(team.id),
          },
        ]
      : []),
    ...(detail?.ancestors ?? []).map((ancestor) => ({
      id: ancestor.id,
      label: ancestor.key,
      onSelect: () => props.onOpenTask(ancestor.id),
    })),
    {
      id: "task",
      label: `${current.key} ${current.title}`,
      picker: {
        label: "Go to task",
        value: current.id,
        options: props.candidates.map((item) => ({
          value: item.id,
          label: `${item.key} ${item.title}`,
          icon: <TaskStatusMark status={item.status} bare />,
          keywords: [item.key],
        })),
        searchLabel: "Go to task…",
        emptyLabel: "No tasks match",
        onPick: (taskId) => {
          if (taskId !== current.id) props.onOpenTask(taskId);
        },
      },
    },
  ];
  return (
    <div className="contents" data-task-view onKeyDown={onKeyDown}>
      <FramedPage
        autoSaveId="task-page"
        toolbar={
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-0.5">
                {touch ? (
                  <IconButton label="Back to the list" onClick={onBack}>
                    <ArrowLeft />
                  </IconButton>
                ) : null}
                {lead}
                <PathLine label="Where this task is" segments={trail} className="pl-1" />
                <TaskMore props={props} current={current} />
              </div>
            }
          >
            <div className="flex items-center gap-0.5">
              {tools}
              <IconButton label="Previous task" shortcut="K" onClick={() => props.onStep(-1)}>
                <ChevronUp />
              </IconButton>
              <IconButton label="Next task" shortcut="J" onClick={() => props.onStep(1)}>
                <ChevronDown />
              </IconButton>
            </div>
          </FramedBar>
        }
        end={{
          id: "task-properties",
          label: "Resize the properties",
          width: 300,
          minWidth: 220,
          maxWidth: 420,
          content: (
            <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pt-3 pr-4 pb-6 pl-2">
              <div className="flex justify-end gap-1.5">
                <IconButton
                  label="Copy link"
                  shortcut="⌘⇧,"
                  onClick={() => props.onCopy(props.linkOf(current), "Link")}
                >
                  <Link2 />
                </IconButton>
                <IconButton
                  label="Copy key"
                  shortcut="⌘."
                  onClick={() => props.onCopy(current.key, "Key")}
                >
                  <Hash />
                </IconButton>
              </div>
              <TaskProperties
                spaceId={props.spaceId}
                task={current}
                teams={props.teams}
                setups={props.setups}
                people={props.people}
                labels={props.labels}
                projects={props.projects}
                cycles={props.cycles}
                onChange={(next) => void props.onUpdate(current, next).catch(() => undefined)}
                onMove={(teamId) => props.onMove(current, teamId)}
                onLabelMade={props.onLabelMade}
              />
            </div>
          ),
        }}
      >
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
          <main
            ref={main}
            tabIndex={-1}
            aria-label={`${current.key} ${current.title}`}
            className="min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
          >
            {!detail ? (
              <PaneLoading
                label="Loading task"
                error={failed ? "This task couldn't load." : undefined}
                onRetry={load}
              />
            ) : (
              <div className="mx-auto w-full max-w-160">
                <TaskWork
                  props={props}
                  detail={detail}
                  current={current}
                  layout="page"
                  title={title}
                  picker={picker}
                  setPicker={setPicker}
                  addingLink={addingLink}
                  setAddingLink={setAddingLink}
                  addingSubtask={addingSubtask}
                  setAddingSubtask={setAddingSubtask}
                  load={load}
                />
              </div>
            )}
          </main>
        </div>
      </FramedPage>
    </div>
  );
}
