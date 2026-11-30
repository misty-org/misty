import { ChevronDown, ChevronUp, MoreHorizontal, Pencil, Plus } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Button,
  CopyButton,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  ListRow,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PaneLoading,
  PriorityMark,
  PullRequestMark,
  RenameItemDialog,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  SidePanel,
  SidePanelHeader,
  TagDots,
  TaskRow,
  TaskStatusMark,
  Text,
  Textarea,
  notify,
  taskPriorityName,
  taskStatusName,
} from "@misty/ui";
import { MistyMarkdown, openAgentThread } from "@/features/agents";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { tasksApi } from "./tasks_api";
import { useTaskEvents } from "./use_tasks";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { TaskConversation } from "./TaskConversation";
import {
  AssigneeMenuItems,
  LabelMenuItems,
  PriorityMenuItems,
  StatusMenuItems,
  assigneeChange,
  assigneeValue,
  branchName,
} from "./TaskMenus";
import { shortDue, taskFacts } from "./TaskFacts";
import type { SpaceProject, SpaceTask, TaskChange, TaskDetail, TaskLabel } from "./task_types";

function dayFrom(offset: number) {
  const day = new Date();
  day.setDate(day.getDate() + offset);
  return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;
}

const dueChoices = [
  { label: "Today", offset: 0 },
  { label: "Tomorrow", offset: 1 },
  { label: "In a week", offset: 7 },
  { label: "In two weeks", offset: 14 },
];

export function TaskPanel({
  spaceId,
  task,
  project,
  people,
  labels,
  onUpdate,
  onClose,
  onStep,
  onOpenTask,
  onAddSubtask,
  menu,
}: {
  spaceId: string;
  task: SpaceTask;
  project: SpaceProject | undefined;
  people: TaskPeople;
  labels: TaskLabel[];
  onUpdate(task: SpaceTask, change: TaskChange): Promise<SpaceTask>;
  onClose(): void;
  onStep(direction: -1 | 1): void;
  onOpenTask(task: SpaceTask): void;
  onAddSubtask(parent: SpaceTask): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const [detail, setDetail] = useState<TaskDetail | null>(null);
  const [failed, setFailed] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [draft, setDraft] = useState<string | null>(null);
  const load = useCallback(() => {
    setFailed(false);
    tasksApi.task(spaceId, task.id).then(setDetail, () => setFailed(true));
  }, [spaceId, task.id]);
  useEffect(() => {
    setDetail(null);
    setDraft(null);
    load();
  }, [load]);
  useTaskEvents(spaceId, (event) => {
    const about = String(event.payload.task_id ?? "");
    const parent = (event.payload.task as SpaceTask | undefined)?.parent_task_id;
    if (about === task.id || parent === task.id) load();
  });

  const current = detail?.task.id === task.id ? { ...detail.task, ...task } : task;
  const change = (next: TaskChange) =>
    void onUpdate(current, next).catch((error: unknown) =>
      notify({
        message: error instanceof Error ? error.message : "That change didn't save.",
        tone: "error",
      }),
    );
  const saveDescription = async () => {
    if (draft === null) return;
    try {
      await onUpdate(current, { description: draft });
      setDraft(null);
      load();
    } catch {
      return;
    }
  };
  const branch = branchName(current);

  return (
    <SidePanel label={`${current.key} ${current.title}`} name={current.key} onClose={onClose}>
      <SidePanelHeader>
        <div className="flex items-center gap-0.5">
          <IconButton label="Previous task" onClick={() => onStep(-1)}>
            <ChevronUp />
          </IconButton>
          <IconButton label="Next task" onClick={() => onStep(1)}>
            <ChevronDown />
          </IconButton>
          <CopyButton label="Copy key" value={current.key} />
          <DropdownMenu>
            <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
            <DropdownMenuContent align="end">
              <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
              {menu(current)}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </SidePanelHeader>
      {!detail && failed ? (
        <PaneLoading label="Loading task" error="This task couldn't load." onRetry={load} />
      ) : (
        <div className="flex flex-col gap-4 px-4 pt-4 pb-10">
          <div className="flex flex-col gap-2">
            <Text size="title" weight="semibold" tone="bright" wrap>
              {current.title}
            </Text>
            {draft !== null ? (
              <div className="flex flex-col gap-2">
                <Textarea
                  autoFocus
                  value={draft}
                  rows={8}
                  aria-label="Description"
                  onChange={(event) => setDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && (event.metaKey || event.ctrlKey))
                      void saveDescription();
                    if (event.key === "Escape") setDraft(null);
                  }}
                />
                <div className="flex justify-end gap-2">
                  <Button variant="quiet" onClick={() => setDraft(null)}>
                    Cancel
                  </Button>
                  <Button variant="primary" onClick={() => void saveDescription()}>
                    Save
                  </Button>
                </div>
              </div>
            ) : current.description ? (
              <div className="cursor-text" onDoubleClick={() => setDraft(current.description)}>
                <MistyMarkdown>{current.description}</MistyMarkdown>
              </div>
            ) : (
              <div>
                <Button variant="quiet" size="sm" icon={Pencil} onClick={() => setDraft("")}>
                  Add a description
                </Button>
              </div>
            )}
            {current.description && draft === null ? (
              <div>
                <Button
                  variant="quiet"
                  size="sm"
                  icon={Pencil}
                  onClick={() => setDraft(current.description)}
                >
                  Edit description
                </Button>
              </div>
            ) : null}
          </div>

          <RowGroupStack>
            <SettingsSection title="Details">
              <SettingsRow label="Status" data-task-field="status">
                <DropdownMenu>
                  <MenuTrigger
                    label="Status"
                    icon={<TaskStatusMark status={current.status} bare />}
                    value={taskStatusName(current.status)}
                  />
                  <DropdownMenuContent align="end">
                    <StatusMenuItems
                      value={current.status}
                      onPick={(status) => change({ status })}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
              </SettingsRow>
              <SettingsRow label="Priority" data-task-field="priority">
                <DropdownMenu>
                  <MenuTrigger
                    label="Priority"
                    icon={<PriorityMark priority={current.priority} bare />}
                    value={taskPriorityName(current.priority)}
                  />
                  <DropdownMenuContent align="end">
                    <PriorityMenuItems
                      value={current.priority}
                      onPick={(priority) => change({ priority })}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
              </SettingsRow>
              <SettingsRow label="Assignee" data-task-field="assignee">
                <DropdownMenu>
                  <MenuTrigger
                    label="Assignee"
                    icon={
                      <PersonOrAgentFace
                        userId={current.assignee_user_id}
                        agentId={current.assignee_agent_id}
                        people={people}
                        size="glyph"
                      />
                    }
                    value={assigneeName(current, people) || "No one"}
                  />
                  <DropdownMenuContent align="end">
                    <AssigneeMenuItems
                      value={assigneeValue(current)}
                      people={people}
                      onPick={(value) => change(assigneeChange(value))}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
              </SettingsRow>
              <SettingsRow label="Labels" data-task-field="labels">
                <DropdownMenu>
                  <MenuTrigger
                    label="Labels"
                    icon={
                      current.label_ids.length ? (
                        <TagDots tags={taskFacts(current, people, labels).labels ?? []} />
                      ) : undefined
                    }
                    value={
                      current.label_ids
                        .map((id) => labels.find((label) => label.id === id)?.name)
                        .filter(Boolean)
                        .join(", ") || "None"
                    }
                    disabled={!labels.length}
                  />
                  <DropdownMenuContent align="end">
                    <LabelMenuItems
                      labels={labels}
                      picked={current.label_ids}
                      onToggle={(id, on) =>
                        change({
                          label_ids: on
                            ? [...current.label_ids, id]
                            : current.label_ids.filter((item) => item !== id),
                        })
                      }
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
              </SettingsRow>
              <SettingsRow label="Due">
                <DropdownMenu>
                  <MenuTrigger label="Due" value={shortDue(current.due_on) ?? "None"} />
                  <DropdownMenuContent align="end">
                    <MenuRadioGroup
                      value={current.due_on ?? ""}
                      onValueChange={(due_on) => change({ due_on })}
                    >
                      {dueChoices.map((choice) => (
                        <MenuRadioItem
                          key={choice.label}
                          value={dayFrom(choice.offset)}
                          label={choice.label}
                        />
                      ))}
                      <MenuRadioItem value="" label="None" />
                    </MenuRadioGroup>
                  </DropdownMenuContent>
                </DropdownMenu>
              </SettingsRow>
              {project ? (
                <SettingsRow label="Project">
                  <Text size="control" tone="muted">
                    {project.name}
                  </Text>
                </SettingsRow>
              ) : null}
            </SettingsSection>

            <SettingsSection title="Work">
              {current.assignee_agent_id && current.agent_thread_id ? (
                <ListRow
                  leading={
                    <PersonOrAgentFace
                      agentId={current.assignee_agent_id}
                      people={people}
                      size="xs"
                    />
                  }
                  label={`${assigneeName(current, people)}'s thread`}
                  onOpen={() =>
                    openAgentThread(current.assignee_agent_id ?? "", current.agent_thread_id)
                  }
                />
              ) : null}
              {current.pull_requests.map((pr) => (
                <ListRow
                  key={`${pr.repo}#${pr.number}`}
                  label={pr.title || `Pull request ${pr.number}`}
                  description={pr.branch || pr.repo}
                  trailing={<PullRequestMark number={pr.number} state={pr.state} bare />}
                  onOpen={() => void openExternalLink(pr.url)}
                />
              ))}
              <ListRow
                label={branch}
                description="Branch name"
                trailing={<CopyButton label="Copy branch name" value={branch} />}
              />
            </SettingsSection>

            {current.parent_task_id ? null : (
              <SettingsSection
                title="Subtasks"
                action={{ label: "Add subtask", icon: Plus, onSelect: () => onAddSubtask(current) }}
              >
                {!detail ? (
                  <PaneLoading inline label="Loading subtasks" />
                ) : detail.subtasks.length ? (
                  detail.subtasks.map((sub) => (
                    <TaskRow
                      key={sub.id}
                      {...taskFacts(sub, people, labels)}
                      status={sub.status}
                      onOpen={() => onOpenTask(sub)}
                    />
                  ))
                ) : (
                  <ListRow label="No subtasks" />
                )}
              </SettingsSection>
            )}
          </RowGroupStack>

          {detail ? (
            <TaskConversation
              spaceId={spaceId}
              task={current}
              detail={detail}
              people={people}
              labels={labels}
              onPosted={load}
            />
          ) : (
            <PaneLoading inline label="Loading activity" />
          )}
        </div>
      )}
      {renaming ? (
        <RenameItemDialog
          key={current.id}
          title="Rename task"
          fieldLabel="Title"
          initialName={current.title}
          onConfirm={async (title) => {
            await onUpdate(current, { title });
          }}
          onClose={() => setRenaming(false)}
        />
      ) : null}
    </SidePanel>
  );
}
