import {
  ArrowLeft,
  ChevronDown,
  ChevronUp,
  GitBranch,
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
  ListRow,
  MenuTrigger,
  SearchablePicker,
  TaskStatusMark,
  Button,
  PaneLoading,
  PullRequestMark,
  SidePanel,
  SidePanelHeader,
  Text,
  notify,
} from "@misty/ui";
import { openAgentThread } from "@/features/agents";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { tasksAPI } from "./tasks_api";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { TaskConversation } from "./TaskConversation";
import { branchName } from "./TaskMenus";
import { TaskProperties } from "./TaskProperties";
import { TaskFiles, TaskRelations, TaskSubtasks } from "./TaskSections";
import { AddLinkDialog, TaskLinks } from "./TaskLinks";
import { TaskDescription, TaskTitleField } from "./TaskWriting";
import { TaskTime } from "./TaskTime";
import { uploadTaskFiles } from "./task_files";
import type { KnownTask } from "./task_editor_extensions";
import type {
  ProjectSetup,
  SpaceProject,
  SpaceTask,
  TaskChange,
  TaskDetail,
  TaskLabel,
  TaskRelationKind,
} from "./task_types";
import { useTaskDetail, useTaskKeys } from "./use_task_panel";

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

function TaskWork({
  props,
  detail,
  current,
  layout,
  title,
  picker,
  setPicker,
  addingLink,
  setAddingLink,
  addingSubtask,
  setAddingSubtask,
  load,
}: {
  props: TaskViewProps;
  detail: TaskDetail;
  current: SpaceTask;
  layout: "panel" | "page";
  title: React.RefObject<HTMLTextAreaElement | null>;
  picker: TaskRelationKind | "parent" | null;
  setPicker(kind: TaskRelationKind | "parent" | null): void;
  addingLink: boolean;
  setAddingLink(adding: boolean): void;
  addingSubtask: boolean;
  setAddingSubtask(adding: boolean): void;
  load(): void;
}) {
  const { spaceId, people, labels, projects, me } = props;
  const project = projects.find((item) => item.id === current.project_id);
  const editable = true;
  const change = (next: TaskChange) =>
    props.onUpdate(current, next).catch((error: unknown) => {
      notify({
        message: error instanceof Error ? error.message : "That change didn't save.",
        tone: "error",
      });
      throw error;
    });
  const files = (list: File[]) =>
    uploadTaskFiles(spaceId, current.id, list).then((made) => {
      if (made.length) load();
      return made;
    });
  const parent = detail.ancestors[detail.ancestors.length - 1];
  return (
    <div className="flex flex-col gap-6 px-6 pt-5 pb-12">
      <div className="flex flex-col gap-2">
        {parent ? (
          <Text size="meta" tone="muted">
            {"Subtask of "}
            <InlineLink onClick={() => props.onOpenTask(parent.id)}>
              {`${parent.key} ${parent.title}`}
            </InlineLink>
          </Text>
        ) : null}
        <TaskTitleField
          ref={title}
          title={current.title}
          editable={editable}
          onSave={(next) => change({ title: next })}
        />
      </div>
      {layout === "panel" ? (
        <TaskProperties
          spaceId={spaceId}
          task={current}
          projects={projects}
          setup={props.setups.find((item) => item.project_id === current.project_id)}
          people={people}
          labels={labels}
          onChange={(next) => void change(next).catch(() => undefined)}
          onMove={(projectId) => props.onMove(current, projectId)}
          onLabelMade={props.onLabelMade}
        />
      ) : null}
      <TaskDescription
        spaceId={spaceId}
        taskId={current.id}
        description={current.description}
        editable={editable}
        onSave={(description) => change({ description })}
        onFiles={files}
        knownTasks={props.taskKeys}
        onOpenTask={(task) => props.onOpenTask(task.id)}
      />
      <TaskSubtasks
        subtasks={detail.subtasks}
        people={people}
        labels={labels}
        editable={editable}
        adding={addingSubtask}
        onAdding={setAddingSubtask}
        onCreate={(name) => props.onCreateSubtask(current, name).then(load)}
        onOpen={(task) => props.onOpenTask(task.id)}
        menu={props.menu}
      />
      <TaskRelations
        spaceId={spaceId}
        task={current}
        relations={detail.relations}
        candidates={props.candidates}
        people={people}
        editable={editable}
        picker={picker}
        onPicker={setPicker}
        onOpenTask={props.onOpenTask}
        onSetParent={(other) =>
          void change({ parent_task_id: other.id }).then(load, () => undefined)
        }
        onChanged={load}
      />
      {(current.assignee_agent_id && current.agent_thread_id) ||
      current.pull_requests.length ||
      project?.github_repo ? (
        <section aria-label="Work" className="flex flex-col">
          {current.assignee_agent_id && current.agent_thread_id ? (
            <ListRow
              leading={
                <PersonOrAgentFace agentId={current.assignee_agent_id} people={people} size="xs" />
              }
              label={`${assigneeName(current, people)}'s thread`}
              onOpen={() =>
                openAgentThread(current.assignee_agent_id ?? "", current.agent_thread_id)
              }
            />
          ) : null}
          {project?.github_repo
            ? current.pull_requests.map((pr) => (
                <ListRow
                  key={`${pr.repo}#${pr.number}`}
                  label={pr.title || `Pull request ${pr.number}`}
                  description={pr.branch || pr.repo}
                  trailing={<PullRequestMark number={pr.number} state={pr.state} bare />}
                  onOpen={() => void openExternalLink(pr.url)}
                />
              ))
            : null}
        </section>
      ) : null}
      <TaskTime
        spaceId={spaceId}
        task={current}
        entries={detail.time_entries}
        people={people}
        me={me}
        onChanged={load}
      />
      <TaskLinks
        spaceId={spaceId}
        task={current}
        links={detail.links}
        editable={editable}
        onAdd={() => setAddingLink(true)}
        onChanged={load}
      />
      <TaskFiles
        spaceId={spaceId}
        task={current}
        attachments={detail.attachments}
        editable={editable}
        me={me}
        onUpload={(list) => void files(list)}
        onChanged={load}
      />
      <TaskConversation
        spaceId={spaceId}
        task={current}
        detail={detail}
        people={people}
        labels={labels}
        onFiles={files}
        onPosted={load}
        knownTasks={props.taskKeys}
        onOpenTask={(task) => props.onOpenTask(task.id)}
      />
      {addingLink ? (
        <AddLinkDialog
          onAdd={(url, name) => tasksAPI.addLink(spaceId, current.id, url, name).then(load)}
          onClose={() => setAddingLink(false)}
        />
      ) : null}
    </div>
  );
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
  const current =
    detail?.task.id === props.task.id ? { ...detail.task, ...props.task } : props.task;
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
          <CopyButton label="Copy branch name" value={branchName(current)} icon={GitBranch} />
          {props.onOpenPage ? (
            <IconButton label="Open as page" onClick={() => props.onOpenPage?.(current)}>
              <Maximize2 />
            </IconButton>
          ) : null}
          <TaskMore props={props} current={current} />
        </div>
      </SidePanelHeader>
      <div className="contents" data-task-view onKeyDown={onKeyDown}>
        {!detail ? (
          <PaneLoading
            label="Loading task"
            error={failed ? "This task couldn't load." : undefined}
            onRetry={load}
          />
        ) : (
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
        )}
      </div>
    </SidePanel>
  );
}

export function TaskPage(props: TaskViewProps & { onBack(): void; header?: React.ReactNode }) {
  const { detail, failed, load } = useTaskDetail(props.spaceId, props.task.id);
  const [picker, setPicker] = useState<TaskRelationKind | "parent" | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [addingSubtask, setAddingSubtask] = useState(false);
  const title = useRef<HTMLTextAreaElement>(null);
  const current =
    detail?.task.id === props.task.id ? { ...detail.task, ...props.task } : props.task;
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
                <IconButton label="Back to the list" shortcut="Esc" onClick={props.onBack}>
                  <ArrowLeft />
                </IconButton>
                <Text size="control" tone="muted" className="shrink-0">
                  {project?.name ?? "Project"}
                </Text>
                {detail?.ancestors.map((ancestor) => (
                  <InlineLink key={ancestor.id} onClick={() => props.onOpenTask(ancestor.id)}>
                    {ancestor.key}
                  </InlineLink>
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
            <CopyButton label="Copy branch name" value={branchName(current)} icon={GitBranch} />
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
                onChange={(next) =>
                  void props.onUpdate(current, next).catch((error: unknown) =>
                    notify({
                      message: error instanceof Error ? error.message : "That change didn't save.",
                      tone: "error",
                    }),
                  )
                }
                onMove={(projectId) => props.onMove(current, projectId)}
                onLabelMade={props.onLabelMade}
              />
            </div>
          ),
        }}
      >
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
      </FramedPage>
    </div>
  );
}
