import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  FieldError,
  Input,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PriorityMark,
  Switch,
  TagDots,
  TaskStatusMark,
  Text,
  Textarea,
  taskPriorityName,
  taskStatusName,
} from "@misty/ui";
import { tasksApi } from "./tasks_api";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import {
  AssigneeMenuItems,
  LabelMenuItems,
  PriorityMenuItems,
  StatusMenuItems,
  assigneeChange,
} from "./TaskMenus";
import type { SpaceProject, SpaceTask, TaskLabel, TaskPriority, TaskStatus } from "./task_types";

export interface NewTaskStart {
  projectId: string;
  status: TaskStatus;
  parent?: SpaceTask;
}

export function NewTaskDialog({
  spaceId,
  start,
  projects,
  people,
  labels,
  onClose,
  onCreated,
}: {
  spaceId: string;
  start: NewTaskStart;
  projects: SpaceProject[];
  people: TaskPeople;
  labels: TaskLabel[];
  onClose(): void;
  onCreated(task: SpaceTask): void;
}) {
  const [projectId, setProjectId] = useState(start.parent?.project_id ?? start.projectId);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [status, setStatus] = useState<TaskStatus>(start.status);
  const [priority, setPriority] = useState<TaskPriority>("none");
  const [assignee, setAssignee] = useState("");
  const [labelIds, setLabelIds] = useState<string[]>([]);
  const [another, setAnother] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const project = projects.find((item) => item.id === projectId);
  const assigneePreview = assigneeChange(assignee);

  const create = async () => {
    if (!title.trim() || !projectId || busy) return;
    setBusy(true);
    setError("");
    try {
      const made = await tasksApi.createTask(spaceId, {
        project_id: projectId,
        title: title.trim(),
        ...(description.trim() ? { description: description.trim() } : {}),
        status,
        priority,
        ...(assignee ? assigneePreview : {}),
        ...(labelIds.length ? { label_ids: labelIds } : {}),
        ...(start.parent ? { parent_task_id: start.parent.id } : {}),
      });
      onCreated(made);
      if (another) {
        setTitle("");
        setDescription("");
      } else onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The task couldn't be made. Try again.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>
            {start.parent ? `New subtask of ${start.parent.key}` : "New task"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {start.parent ? null : (
            <div>
              <DropdownMenu>
                <MenuTrigger label="Project" value={project?.name ?? "Pick a project"} size="sm" />
                <DropdownMenuContent align="start">
                  <MenuRadioGroup value={projectId} onValueChange={setProjectId}>
                    {projects
                      .filter((item) => !item.archived_at)
                      .map((item) => (
                        <MenuRadioItem key={item.id} value={item.id} label={item.name} />
                      ))}
                  </MenuRadioGroup>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          )}
          <div className="flex flex-col gap-1">
            <Input
              autoFocus
              variant="title"
              value={title}
              placeholder="Task title"
              aria-label="Task title"
              maxLength={240}
              onChange={(event) => setTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  void create();
                }
              }}
            />
            <Textarea
              value={description}
              rows={4}
              placeholder="Add a description"
              aria-label="Description"
              onChange={(event) => setDescription(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void create();
              }}
            />
          </div>
          <div className="flex min-w-0 gap-2 overflow-hidden">
            <DropdownMenu>
              <MenuTrigger
                size="sm"
                variant="secondary"
                label="Status"
                icon={<TaskStatusMark status={status} bare />}
                value={taskStatusName(status)}
              />
              <DropdownMenuContent align="start">
                <StatusMenuItems value={status} onPick={setStatus} />
              </DropdownMenuContent>
            </DropdownMenu>
            <DropdownMenu>
              <MenuTrigger
                size="sm"
                variant="secondary"
                label="Priority"
                icon={<PriorityMark priority={priority} bare />}
                value={priority === "none" ? "Priority" : taskPriorityName(priority)}
              />
              <DropdownMenuContent align="start">
                <PriorityMenuItems value={priority} onPick={setPriority} />
              </DropdownMenuContent>
            </DropdownMenu>
            <DropdownMenu>
              <MenuTrigger
                size="sm"
                variant="secondary"
                label="Assignee"
                icon={
                  <PersonOrAgentFace
                    userId={assigneePreview.assignee_user_id}
                    agentId={assigneePreview.assignee_agent_id}
                    people={people}
                    size="glyph"
                  />
                }
                value={assigneeName(assigneePreview, people) || "Assignee"}
              />
              <DropdownMenuContent align="start">
                <AssigneeMenuItems value={assignee} people={people} onPick={setAssignee} />
              </DropdownMenuContent>
            </DropdownMenu>
            {labels.length ? (
              <DropdownMenu>
                <MenuTrigger
                  size="sm"
                  variant="secondary"
                  label="Labels"
                  icon={
                    labelIds.length ? (
                      <TagDots
                        tags={labelIds
                          .map((id) => labels.find((label) => label.id === id))
                          .filter((label): label is TaskLabel => Boolean(label))
                          .map((label) => ({ name: label.name, color: label.tone }))}
                      />
                    ) : undefined
                  }
                  value={labelIds.length ? `${labelIds.length} labels` : "Labels"}
                />
                <DropdownMenuContent align="start">
                  <LabelMenuItems
                    labels={labels}
                    picked={labelIds}
                    onToggle={(id, on) =>
                      setLabelIds((previous) =>
                        on ? [...previous, id] : previous.filter((item) => item !== id),
                      )
                    }
                  />
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </div>
          <FieldError id="new-task-error" message={error || undefined} />
          <label className="flex items-center gap-2 self-start">
            <Switch checked={another} onCheckedChange={setAnother} aria-label="Make another" />
            <Text size="meta" tone="muted">
              Make another
            </Text>
          </label>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!title.trim() || !projectId || busy}
            onClick={() => void create()}
          >
            Create task
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
