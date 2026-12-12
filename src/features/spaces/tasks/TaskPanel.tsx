import {
  ArrowLeft,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Maximize2,
  MoreHorizontal,
} from "lucide-react";
import { useRef, useState } from "react";
import {
  CopyButton,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  FramedPage,
  IconButton,
  InlineLink,
  MenuTrigger,
  SearchablePicker,
  TaskStatusMark,
  Button,
  PaneLoading,
  SidePanel,
  SidePanelHeader,
  Text,
} from "@misty/ui";
import { SaveChangesBar } from "@/features/settings";
import { type TaskPeople } from "./TaskFace";
import { TaskProperties } from "./TaskProperties";
import type { KnownTask } from "./task_editor_extensions";
import type {
  ProjectSetup,
  SpaceProject,
  SpaceTask,
  TaskChange,
  TaskLabel,
  TaskRelationKind,
} from "./task_types";
import { useTaskDetail, useTaskKeys } from "./use_task_panel";
import { useTaskDraft } from "./use_task_draft";
import { TaskWork } from "./TaskWork";

export interface TaskViewProps {
  spaceId: string;
  task: SpaceTask;
  projects: SpaceProject[];
  setups: ProjectSetup[];
  people: TaskPeople;
  labels: TaskLabel[];
  me: string;
  candidates: SpaceTask[];
  onUpdate(task: SpaceTask, change: TaskChange): Promise<SpaceTask>;
  onClose(): void;
  onStep(direction: -1 | 1): void;
  onOpenTask(taskId: string): void;
  onOpenPage?(task: SpaceTask): void;
  onCreateSubtask(parent: SpaceTask, title: string): Promise<SpaceTask>;
  onMove(task: SpaceTask, projectId: string): void;
  onDelete(task: SpaceTask): void;
  onCopy(text: string, what: string): void;
  linkOf(task: SpaceTask): string;
  taskKeys(): Map<string, KnownTask>;
  onLabelMade(): void;
  menu(task: SpaceTask): React.ReactNode;
}

function useTaskView(props: TaskViewProps, base: SpaceTask) {
  const draft = useTaskDraft(base, props.onUpdate);
  const view: TaskViewProps = {
    ...props,
    task: draft.shown,
    onUpdate: (_task, change) => draft.stage(change),
    onClose: draft.leave(props.onClose),
    onStep: draft.leave(props.onStep),
    onOpenTask: draft.leave(props.onOpenTask),
    onOpenPage: props.onOpenPage ? draft.leave(props.onOpenPage) : undefined,
  };
  return { draft, view, current: draft.shown };
}

function TaskSaveBar({ draft }: { draft: ReturnType<typeof useTaskDraft> }) {
  return draft.dirty ? (
    <SaveChangesBar attention={draft.attention} onCancel={draft.discard} onSave={draft.save} />
  ) : null;
}

function TaskMore({ props, current }: { props: TaskViewProps; current: SpaceTask }) {
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
      <DropdownMenuContent align="end">{props.menu(current)}</DropdownMenuContent>
    </DropdownMenu>
  );
}

export function TaskPanel({ floating = false, ...input }: TaskViewProps & { floating?: boolean }) {
  const { detail, failed, load } = useTaskDetail(input.spaceId, input.task.id);
  const [picker, setPicker] = useState<TaskRelationKind | "parent" | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [addingSubtask, setAddingSubtask] = useState(false);
  const title = useRef<HTMLTextAreaElement>(null);
  const base = detail?.task.id === input.task.id ? { ...detail.task, ...input.task } : input.task;
  const { draft, view: props, current } = useTaskView(input, base);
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
    <SidePanel
      label={`${current.key} ${current.title}`}
      name={current.key}
      floating={floating}
      width={500}
      onClose={props.onClose}
    >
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
        <TaskSaveBar draft={draft} />
      </div>
    </SidePanel>
  );
}

export function TaskPage({
  onBack,
  ...input
}: TaskViewProps & { onBack(): void; header?: React.ReactNode }) {
  const { detail, failed, load } = useTaskDetail(input.spaceId, input.task.id);
  const [picker, setPicker] = useState<TaskRelationKind | "parent" | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [addingSubtask, setAddingSubtask] = useState(false);
  const title = useRef<HTMLTextAreaElement>(null);
  const base = detail?.task.id === input.task.id ? { ...detail.task, ...input.task } : input.task;
  const { draft, view: props, current } = useTaskView(input, base);
  const back = draft.leave(onBack);
  const onKeyDown = useTaskKeys(
    props,
    current,
    detail,
    title,
    setPicker,
    setAddingLink,
    setAddingSubtask,
  );
  const project = props.projects.find((item) => item.id === current.project_id);
  const siblings = props.candidates;
  return (
    <div className="contents" data-task-view onKeyDown={onKeyDown}>
      <FramedPage
        autoSaveId="task-page"
        header={
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-1">
                <IconButton label="Back to the list" shortcut="Esc" onClick={back}>
                  <ArrowLeft />
                </IconButton>
                <Text size="control" tone="muted" className="shrink-0">
                  {project?.name ?? "Project"}
                </Text>
                <Text size="meta" tone="muted" bare className="inline-flex shrink-0">
                  <ChevronRight aria-hidden />
                </Text>
                {detail?.ancestors.map((ancestor) => (
                  <span key={ancestor.id} className="inline-flex shrink-0 items-center gap-1">
                    <InlineLink onClick={() => props.onOpenTask(ancestor.id)}>
                      {ancestor.key}
                    </InlineLink>
                    <Text size="meta" tone="muted" bare className="inline-flex shrink-0">
                      <ChevronRight aria-hidden />
                    </Text>
                  </span>
                ))}
                <SearchablePicker
                  label="Task"
                  value={current.id}
                  options={siblings.map((item) => ({
                    value: item.id,
                    label: `${item.key} ${item.title}`,
                    icon: <TaskStatusMark status={item.status} bare />,
                    keywords: [item.key],
                  }))}
                  searchLabel="Go to task…"
                  emptyLabel="No tasks match"
                  onPick={(taskId) => {
                    if (taskId !== current.id) props.onOpenTask(taskId);
                  }}
                  trigger={
                    <Button variant="quiet" size="sm" aria-label="Go to task">
                      {`${current.key} ${current.title}`}
                    </Button>
                  }
                />
              </div>
            }
          >
            <IconButton label="Previous task" shortcut="K" onClick={() => props.onStep(-1)}>
              <ChevronUp />
            </IconButton>
            <IconButton label="Next task" shortcut="J" onClick={() => props.onStep(1)}>
              <ChevronDown />
            </IconButton>
            <CopyButton label="Copy key" value={current.key} />
            <TaskMore props={props} current={current} />
          </FramedBar>
        }
        end={{
          id: "task-properties",
          label: "Resize the properties",
          width: 300,
          minWidth: 260,
          maxWidth: 420,
          content: (
            <div className="flex flex-col gap-2 px-3 py-4">
              <TaskProperties
                spaceId={props.spaceId}
                task={current}
                projects={props.projects}
                setup={props.setups.find((item) => item.project_id === current.project_id)}
                people={props.people}
                labels={props.labels}
                onChange={(next) => void props.onUpdate(current, next)}
                onMove={(projectId) => props.onMove(current, projectId)}
                onLabelMade={props.onLabelMade}
              />
            </div>
          ),
        }}
      >
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
          <main
            aria-label={`${current.key} ${current.title}`}
            className="min-h-0 min-w-0 flex-1 overflow-y-auto"
          >
            {!detail ? (
              <PaneLoading
                label="Loading task"
                error={failed ? "This task couldn't load." : undefined}
                onRetry={load}
              />
            ) : (
              <div className="mx-auto w-full max-w-180">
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
          <TaskSaveBar draft={draft} />
        </div>
      </FramedPage>
    </div>
  );
}
