import { useRef, useState } from "react";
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
  Kbd,
  LetterTile,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PriorityMark,
  Separator,
  Surface,
  Switch,
  TaskStatusMark,
  Text,
  projectIcons,
  taskPriorityName,
  taskStatusName,
  useTouch,
} from "@misty/ui";
import { CalendarDays, CalendarRange, FolderKanban, LayoutTemplate, Repeat } from "lucide-react";
import { tasksAPI } from "./tasks_api";
import { TaskDatePicker } from "./TaskPickers";
import { recurrenceWords, TaskRepeatPicker } from "./TaskRepeat";
import { TaskTextEditor } from "./TaskTextEditor";
import { ChipRow, ChipRows, FieldChip, LabelsChip, orderedFields } from "./TaskDraftChips";
import { plainDay } from "./task_dates";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { AssigneeMenuItems, PriorityMenuItems, StatusMenuItems, assigneeChange } from "./TaskMenus";
import type {
  ProjectSetup,
  SpaceProject,
  SpaceTask,
  TaskLabel,
  TaskPriority,
  TaskRecurrence,
  TaskStatus,
  TaskTemplate,
} from "./task_types";

export interface NewTaskStart {
  projectId: string;
  status: TaskStatus;
  parent?: SpaceTask;
  columnId?: string;
  dueOn?: string;
}

export function NewTaskDialog({
  spaceId,
  start,
  projects,
  setups,
  people,
  labels,
  onLabelMade,
  onClose: closeDialog,
  onCreated,
}: {
  spaceId: string;
  start: NewTaskStart;
  projects: SpaceProject[];
  setups: ProjectSetup[];
  people: TaskPeople;
  labels: TaskLabel[];
  onLabelMade(): void;
  onClose(): void;
  onCreated(task: SpaceTask): void;
}) {
  const touch = useTouch();
  const lastMade = useRef<SpaceTask | null>(null);
  const onClose = () => {
    closeDialog();
    const made = lastMade.current;
    lastMade.current = null;
    if (made) onCreated(made);
  };
  const [projectId, setProjectId] = useState(start.parent?.project_id ?? start.projectId);
  const [templateId, setTemplateId] = useState("");
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [startingText, setStartingText] = useState("");
  const [status, setStatus] = useState<TaskStatus>(start.status);
  const [priority, setPriority] = useState<TaskPriority>("none");
  const [assignee, setAssignee] = useState("");
  const [labelIds, setLabelIds] = useState<string[]>([]);
  const [startOn, setStartOn] = useState("");
  const [dueOn, setDueOn] = useState(start.dueOn ?? "");
  const [recurrence, setRecurrence] = useState<TaskRecurrence | undefined>();
  const [fields, setFields] = useState<Record<string, string>>({});
  const [another, setAnother] = useState(false);
  const [editorKey, setEditorKey] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [discarding, setDiscarding] = useState(false);
  const project = projects.find((item) => item.id === projectId);
  const setup = setups.find((item) => item.project_id === projectId);
  const templates = setup?.templates ?? [];
  const template = templates.find((item) => item.id === templateId);
  const ProjectGlyph = setup?.icon ? projectIcons[setup.icon] : undefined;
  const projectFields = orderedFields(setup?.fields);
  const fieldValues = Object.fromEntries(
    Object.entries(fields).filter(
      ([id, value]) => value && projectFields.some((field) => field.id === id),
    ),
  );
  const dirty = Boolean(
    (title.trim() && title.trim() !== template?.title) ||
    (description.trim() && description.trim() !== startingText.trim()),
  );
  const close = () => (dirty ? setDiscarding(true) : onClose());
  const assigneePreview = assigneeChange(assignee);

  const applyTemplate = (next: TaskTemplate | undefined) => {
    setTemplateId(next?.id ?? "");
    setTitle(next?.title ?? "");
    setDescription(next?.description ?? "");
    setStartingText(next?.description ?? "");
    setPriority(next?.priority ?? "none");
    setLabelIds(next?.label_ids ?? []);
    setFields(next?.fields ?? {});
    setEditorKey((key) => key + 1);
  };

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
        ...(recurrence ? { recurrence } : {}),
        ...(Object.keys(fieldValues).length ? { fields: fieldValues } : {}),
        ...(start.parent ? { parent_task_id: start.parent.id } : {}),
      });
      if (another) {
        lastMade.current = made;
        setTitle(template?.title ?? "");
        setDescription(template?.description ?? "");
        setEditorKey((key) => key + 1);
      } else {
        lastMade.current = null;
        onClose();
        onCreated(made);
      }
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
          <DialogBody className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <Input
                variant="bare"
                autoFocus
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
              <Surface tone="none" edge="hairline" radius="lg" className="min-h-20 px-3 py-2">
                <TaskTextEditor
                  key={editorKey}
                  spaceId={spaceId}
                  markdown={startingText}
                  editable
                  size="task"
                  label="Description"
                  placeholder="Add description…"
                  onChange={setDescription}
                  onSubmit={() => void create()}
                />
              </Surface>
            </div>
            <Separator />
            <ChipRows>
              <ChipRow>
                {start.parent ? null : (
                  <DropdownMenu key="project">
                    <MenuTrigger
                      size="sm"
                      variant="secondary"
                      chevron={false}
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
                      <MenuRadioGroup
                        value={projectId}
                        onValueChange={(next) => {
                          setProjectId(next);
                          if (template) applyTemplate(undefined);
                          else setFields({});
                        }}
                      >
                        {projects
                          .filter((item) => !item.archived_at)
                          .map((item) => (
                            <MenuRadioItem key={item.id} value={item.id} label={item.name} />
                          ))}
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                )}
                {templates.length ? (
                  <DropdownMenu key="template">
                    <MenuTrigger
                      size="sm"
                      variant="secondary"
                      chevron={false}
                      label="Template"
                      icon={<LayoutTemplate aria-hidden />}
                      value={template?.name ?? "Template"}
                    />
                    <DropdownMenuContent align="start">
                      <MenuRadioGroup
                        value={templateId}
                        onValueChange={(next) =>
                          applyTemplate(templates.find((item) => item.id === next))
                        }
                      >
                        <MenuRadioItem value="" label="No template" />
                        {templates.map((item) => (
                          <MenuRadioItem key={item.id} value={item.id} label={item.name} />
                        ))}
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                ) : null}
                <DropdownMenu key="status">
                  <MenuTrigger
                    size="sm"
                    variant="secondary"
                    chevron={false}
                    label="Status"
                    icon={<TaskStatusMark status={status} bare />}
                    value={taskStatusName(status)}
                  />
                  <DropdownMenuContent align="start">
                    <StatusMenuItems value={status} onPick={setStatus} />
                  </DropdownMenuContent>
                </DropdownMenu>
                <DropdownMenu key="priority">
                  <MenuTrigger
                    size="sm"
                    variant="secondary"
                    chevron={false}
                    label="Priority"
                    icon={<PriorityMark priority={priority} bare />}
                    value={priority === "none" ? "Priority" : taskPriorityName(priority)}
                  />
                  <DropdownMenuContent align="start">
                    <PriorityMenuItems value={priority} onPick={setPriority} />
                  </DropdownMenuContent>
                </DropdownMenu>
                <DropdownMenu key="assignee">
                  <MenuTrigger
                    size="sm"
                    variant="secondary"
                    chevron={false}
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
              </ChipRow>
              <ChipRow>
                <TaskDatePicker
                  key="start"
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
                  key="due"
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
                <TaskRepeatPicker
                  key="repeat"
                  value={recurrence}
                  onChange={(rule) => setRecurrence(rule ?? undefined)}
                  trigger={
                    <Button variant="secondary" size="sm" icon={Repeat}>
                      {recurrence ? recurrenceWords(recurrence) : "Repeat"}
                    </Button>
                  }
                />
                <LabelsChip
                  key="labels"
                  spaceId={spaceId}
                  labels={labels}
                  picked={labelIds}
                  onChange={setLabelIds}
                  onLabelMade={onLabelMade}
                />
                {projectFields.map((field) => (
                  <FieldChip
                    key={field.id}
                    field={field}
                    value={fields[field.id] ?? ""}
                    onChange={(next) =>
                      setFields((previous) => ({ ...previous, [field.id]: next }))
                    }
                  />
                ))}
              </ChipRow>
            </ChipRows>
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
              <span>Create task</span>
              {touch ? null : <Kbd>⌘↵</Kbd>}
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
