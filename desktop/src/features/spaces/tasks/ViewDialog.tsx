import { useState } from "react";
import { Layers } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  IconButton,
  Input,
  OptionSelect,
} from "@misty-ui/desktop";
import type { SavedView } from "@misty/core/tasks/projectTypes";
import { ToneIcon, iconNamed } from "./ToneIcon";
import { ToneIconPicker } from "./ToneIconPicker";
import { looks } from "./taskDisplay";
import { tasksAPI } from "./tasksApi";
import type { TasksPageState } from "./useTasksPageState";

export interface NewViewStart {
  kind: SavedView["kind"];
  name: string;
  config: Record<string, unknown>;
  teamId?: string;
  projectId?: string;
  /** The view being changed, where it isn't a new one. */
  view?: SavedView;
  /** The list it is made from, which goes back to how it was once the view has it. */
  from?: string;
}

const wholeSpace = "space";

/** Names a view, and says where it stands and who sees it. */
export function ViewDialog({ s, start }: { s: TasksPageState; start: NewViewStart }) {
  const { view } = start;
  const [name, setName] = useState(start.name);
  const [description, setDescription] = useState(view?.description ?? "");
  const [look, setLook] = useState({ icon: view?.icon ?? "", tone: view?.tone ?? 0 });
  const [shared, setShared] = useState(view?.shared ?? true);
  const [teamId, setTeamId] = useState(start.teamId ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const close = () => s.setMakingView(null);
  const save = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    const words = { name: name.trim(), description: description.trim(), shared, ...look };
    try {
      if (view) await s.work.changeView(view, words);
      else {
        const made = await tasksAPI.createView(s.place, {
          ...words,
          kind: start.kind,
          config: start.config,
          ...(start.projectId
            ? { project_id: start.projectId }
            : teamId
              ? { team_id: teamId }
              : {}),
        });
        s.work.placeView(made);
        if (start.from) looks.clear(start.from);
        const { scope } = s;
        // Where the page has tabs for its views, the new one opens beside the others.
        const beside =
          made.kind === "tasks" &&
          ((scope.kind === "project" && made.project_id === scope.id) ||
            (scope.kind === "team" && made.team_id === scope.id));
        if (beside) s.go(scope, made.id);
        else s.go({ kind: "view", id: made.id });
      }
      close();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The view couldn't be saved. Try again.");
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{view ? "Edit view" : "New view"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name">
            <span className="flex items-center gap-2">
              <ToneIconPicker
                label="View"
                {...look}
                onPick={(change) => setLook((now) => ({ ...now, ...change }))}
                trigger={
                  <IconButton label="View icon" variant="secondary">
                    <ToneIcon icon={iconNamed(look.icon, Layers)} tone={look.tone} />
                  </IconButton>
                }
              />
              <Input
                autoFocus
                aria-label="Name"
                value={name}
                maxLength={60}
                onFocus={(event) => event.target.select()}
                onChange={(event) => setName(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void save();
                }}
              />
            </span>
          </Field>
          <Field label="Description (optional)">
            <Input
              value={description}
              maxLength={200}
              onChange={(event) => setDescription(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void save();
              }}
            />
          </Field>
          {view || start.projectId ? null : (
            <Field label="Where">
              <OptionSelect
                aria-label="Where"
                value={teamId || wholeSpace}
                onValueChange={(value) => setTeamId(value === wholeSpace ? "" : value)}
                options={[
                  { value: wholeSpace, label: s.space.name },
                  ...s.teams.map((team) => ({ value: team.id, label: team.name })),
                ]}
              />
            </Field>
          )}
          <Field label="Who sees it">
            <ChoiceGroup
              label="Who sees it"
              track="grid"
              value={shared ? "everyone" : "me"}
              onChange={(value) => setShared(value === "everyone")}
              options={[
                { value: "everyone", label: "Everyone" },
                { value: "me", label: "Only you" },
              ]}
            />
          </Field>
          <FieldError id="view-error" message={error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={!name.trim() || busy} onClick={() => void save()}>
            {view ? "Done" : "Create view"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
