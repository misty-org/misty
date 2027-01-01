import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  IconButton,
  Input,
  Textarea,
} from "@misty-ui/desktop";
import type { ProjectChange } from "@misty/core/tasks/projectTypes";
import { ChipRow } from "./TaskDraftChips";
import { TaskTextEditor } from "./TaskTextEditor";
import { ProjectIcon, ToneIcon, iconNamed } from "./ToneIcon";
import { ToneIconPicker } from "./ToneIconPicker";
import {
  ProjectFactPicker,
  projectFrom,
  type ProjectFactsOf,
  type ProjectField,
} from "./places/ProjectFacts";
import { DraftMilestones } from "./places/MilestoneFields";
import { inTeam } from "./taskScope";
import { tasksAPI } from "./tasksApi";
import type { TasksPageState } from "./useTasksPageState";

/** What a new project starts with, such as the team it is made in. */
export type NewProjectStart = Partial<ProjectFactsOf>;

/** What a project made from where the page is starts with. */
export const startOfProject = (s: TasksPageState): NewProjectStart =>
  inTeam(s.scope) ? { team_ids: [s.scope.id] } : {};

const fields: readonly ProjectField[] = [
  "status",
  "priority",
  "lead",
  "members",
  "teams",
  "repository",
  "start",
  "target",
];

export function NewProjectDialog({ s, start }: { s: TasksPageState; start: NewProjectStart }) {
  const [draft, setDraft] = useState<ProjectChange & ProjectFactsOf>(() => ({
    name: "",
    summary: "",
    description: "",
    icon: "",
    tone: 0,
    status: "backlog",
    priority: "none",
    member_ids: [],
    team_ids: s.defaultTeam ? [s.defaultTeam.id] : [],
    ...start,
  }));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const change = (next: ProjectChange) => setDraft((now) => ({ ...now, ...next }));
  const close = () => s.setMakingProject(null);
  const ready = Boolean(draft.name?.trim() && draft.team_ids.length);
  const create = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError("");
    try {
      const made = await tasksAPI.createProject(s.place, {
        ...draft,
        name: draft.name!.trim(),
        team_ids: draft.team_ids,
      });
      s.work.placeProject(made);
      close();
      s.go({ kind: "project", id: made.id });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The project couldn't be made. Try again.");
      setBusy(false);
    }
  };
  const written = Boolean(
    draft.name?.trim() || draft.description?.trim() || draft.milestones?.length,
  );
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent
        size="lg"
        placement="top"
        onInteractOutside={(event) => {
          if (written) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>New project</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex items-start gap-2">
            <ToneIconPicker
              label="Project"
              icon={draft.icon ?? ""}
              tone={draft.tone ?? 0}
              onPick={change}
              trigger={
                <IconButton label="Project icon" variant="secondary">
                  <ToneIcon icon={iconNamed(draft.icon, ProjectIcon)} tone={draft.tone} />
                </IconButton>
              }
            />
            <div className="min-w-0 flex-1">
              <Textarea
                variant="title"
                rows={1}
                autoFocus
                value={draft.name}
                placeholder="Project name"
                aria-label="Project name"
                maxLength={80}
                onChange={(event) => change({ name: event.target.value.replace(/\n/g, "") })}
                onKeyDown={(event) => {
                  if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
                  event.preventDefault();
                  void create();
                }}
              />
            </div>
          </div>
          <Input
            variant="bare"
            value={draft.summary}
            placeholder="Add a short summary…"
            aria-label="Summary"
            className="-mx-1.5"
            maxLength={240}
            onChange={(event) => change({ summary: event.target.value })}
            onKeyDown={(event) => {
              if (event.key === "Enter") void create();
            }}
          />
          <ChipRow>
            {fields.map((field) => (
              <ProjectFactPicker
                key={field}
                field={field}
                project={draft}
                from={projectFrom(s)}
                onChange={change}
                button={({ label, icon, value }) => (
                  <Button variant="secondary" size="sm" aria-label={label} icon={icon}>
                    {value}
                  </Button>
                )}
              />
            ))}
          </ChipRow>
          <div className="min-h-24">
            <TaskTextEditor
              spaceId={s.place}
              markdown=""
              editable
              size="task"
              label="Description"
              placeholder="What is it for, and how will you know it worked?"
              onChange={(description) => change({ description })}
              onSubmit={() => void create()}
            />
          </div>
          <DraftMilestones
            milestones={draft.milestones ?? []}
            onChange={(milestones) => change({ milestones })}
          />
          <FieldError id="new-project-error" message={error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={!ready || busy} onClick={() => void create()}>
            Create project
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
