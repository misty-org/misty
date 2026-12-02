import { useState } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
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
  LetterTile,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PriorityMark,
  Switch,
  TagDots,
  TaskStatusMark,
  Text,
  projectIcons,
  taskPriorityName,
  taskStatusName,
} from "@misty/ui";
import { CalendarDays, CalendarRange, FolderKanban, Tag } from "lucide-react";
import { tasksAPI } from "./tasks_api";
import { TaskDatePicker } from "./TaskPickers";
import { TaskTextEditor } from "./TaskTextEditor";
import { plainDay } from "./task_dates";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import {
  AssigneeMenuItems,
  LabelMenuItems,
  PriorityMenuItems,
  StatusMenuItems,
  assigneeChange,
} from "./TaskMenus";
import type {
  ProjectSetup,
  SpaceProject,
  SpaceTask,
  TaskLabel,
  TaskPriority,
  TaskStatus,
} from "./task_types";

export interface NewTaskStart {
  projectId: string;
  status: TaskStatus;
  parent?: SpaceTask;
  columnId?: string;
}

export function NewTaskDialog({
  spaceId,
  start,
  projects,
  setups,
  people,
  labels,
  onClose,
  onCreated,
}: {
  spaceId: string;
  start: NewTaskStart;
  projects: SpaceProject[];
  setups: ProjectSetup[];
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
  const [startOn, setStartOn] = useState("");
  const [dueOn, setDueOn] = useState("");
  const [another, setAnother] = useState(false);
  const [editorKey, setEditorKey] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [discarding, setDiscarding] = useState(false);
  const project = projects.find((item) => item.id === projectId);
  const projectIcon = setups.find((setup) => setup.project_id === projectId)?.icon;
  const ProjectGlyph = projectIcon ? projectIcons[projectIcon] : undefined;
  const dirty = Boolean(title.trim() || description.trim());
  const close = () => (dirty ? setDiscarding(true) : onClose());
  const assigneePreview = assigneeChange(assignee);

  const create = async () => {
    if (!title.trim() || !projectId || busy) return;
    setBusy(true);
    setError("");
    try {
      const made = await tasksAPI.createTask(spaceId, {
        project_id: projectId,
        title: title.trim(),
        ...(description.trim() ? { description: description.trim() } : {}),
        status,
        ...(start.columnId && status === start.status && projectId === start.projectId
          ? { column_id: start.columnId }
          : {}),
        priority,
        ...(assignee ? assigneePreview : {}),
        ...(labelIds.length ? { label_ids: labelIds } : {}),
        ...(startOn ? { start_on: startOn } : {}),
        ...(dueOn ? { due_on: dueOn } : {}),
        ...(start.parent ? { parent_task_id: start.parent.id } : {}),
      });
      onCreated(made);
      if (another) {
        setTitle("");
        setDescription("");
        setEditorKey((key) => key + 1);
      } else onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The task couldn't be made. Try again.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
        <DialogContent size="lg">
          <DialogHeader>
            <DialogTitle>
              {start.parent ? `New subtask of ${start.parent.key}` : "New task"}
            </DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-4">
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
              <TaskTextEditor
                key={editorKey}
                spaceId={spaceId}
                markdown=""
                editable
                size="task"
                label="Description"
                placeholder="Add a description for your task…"
                onChange={setDescription}
                onSubmit={() => void create()}
              />
            </div>
            <div className="flex min-w-0 gap-2 overflow-hidden">
              {start.parent ? null : (
                <DropdownMenu>
                  <MenuTrigger
                    size="sm"
                    variant="secondary"
                    label="Project"
                    icon={
                      ProjectGlyph ? (
                        <ProjectGlyph aria-hidden />
                      ) : project ? (
                        <LetterTile name={project.name} size="glyph" />
                      ) : (
                        <FolderKanban aria-hidden />
                      )
                    }
                    value={project?.name ?? "Select project"}
                  />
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
              )}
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
                  value={assigneeName(assigneePreview, people) || "Assign"}
                />
                <DropdownMenuContent align="start">
                  <AssigneeMenuItems value={assignee} people={people} onPick={setAssignee} />
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
            <div className="flex min-w-0 gap-2 overflow-hidden">
              <TaskDatePicker
                label="Start date"
                placeholder="Set start date…"
                value={startOn}
                max={dueOn || undefined}
                onChange={setStartOn}
                trigger={
                  <Button variant="secondary" size="sm" icon={CalendarRange}>
                    {startOn ? `Starts ${plainDay(startOn)}` : "Start date"}
                  </Button>
                }
              />
              <TaskDatePicker
                label="Due date"
                placeholder="Set due date…"
                value={dueOn}
                min={startOn || undefined}
                onChange={setDueOn}
                trigger={
                  <Button variant="secondary" size="sm" icon={CalendarDays}>
                    {dueOn ? `Due ${plainDay(dueOn)}` : "Due date"}
                  </Button>
                }
              />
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
                      ) : (
                        <Tag aria-hidden />
                      )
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
          </DialogBody>
          <DialogFooter
            start={
              <label className="flex items-center gap-2">
                <Switch checked={another} onCheckedChange={setAnother} aria-label="Create more" />
                <Text size="meta" tone="muted">
                  Create more
                </Text>
              </label>
            }
          >
            <Button variant="quiet" onClick={close}>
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
      <AlertDialog open={discarding} onOpenChange={setDiscarding}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard task?</AlertDialogTitle>
            <AlertDialogDescription>Your unsaved task details will be lost.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction variant="danger" onClick={onClose}>
              Discard
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
