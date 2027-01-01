import { useState } from "react";
import { ArrowLeft } from "lucide-react";
import {
  Button,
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
  ProjectSourcePicker,
  Spinner,
  type ProjectSource,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { typedRepository } from "@misty/core/tasks/teamSource";
import { addLocalRepository, type LocalRepositoryEntry } from "./repositoryRegistry";
import { pickWorkspaceDirectory } from "./workspacesHelpers";
import { failureText } from "./worktrees";

type Step = Exclude<ProjectSource, "local">;

const steps: Record<Step, { title: string; field: string; placeholder: string; submit: string }> = {
  blank: {
    title: "New project",
    field: "Project name",
    placeholder: "e.g. storefront",
    submit: "Create",
  },
  url: {
    title: "Git URL",
    field: "Repository URL",
    placeholder: "https://github.com/org/repo.git",
    submit: "Clone",
  },
  github: {
    title: "GitHub repository",
    field: "GitHub repository",
    placeholder: "owner/repo",
    submit: "Clone",
  },
};

/** Brings a project into Build: a new one, a folder here, or a repository to clone. */
export function AddProjectDialog({
  open,
  ...props
}: {
  open: boolean;
  account: string;
  scope: string;
  onClose(): void;
  onAdded(added: LocalRepositoryEntry): void;
}) {
  return open ? <AddProject {...props} /> : null;
}

function AddProject({
  account,
  scope,
  onClose,
  onAdded,
}: {
  account: string;
  scope: string;
  onClose(): void;
  onAdded(added: LocalRepositoryEntry): void;
}) {
  const [step, setStep] = useState<Step>();
  const [query, setQuery] = useState("");
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const choose = (source: ProjectSource, filter: string) => {
    if (source === "local") {
      onClose();
      void pickWorkspaceDirectory(account, scope, () => {}).then((added) => {
        if (added) onAdded(added);
      });
      return;
    }
    setQuery(filter);
    setTyped("");
    setError("");
    setStep(source);
  };

  /** Where the project is now, or nothing when the person closed the folder picker. */
  const make = async (source: Step) => {
    if (source === "blank")
      return invoke<string | null>("repository_new", { account, name: typed.trim() });
    const { url, problem } = typedRepository(source, typed);
    if (problem) throw new Error(problem);
    const made = await invoke<{ path: string } | null>("repository_clone", { account, url });
    return made?.path;
  };

  const submit = async () => {
    if (!step || busy || !typed.trim()) return;
    setBusy(true);
    setError("");
    try {
      const path = await make(step);
      const added = path
        ? addLocalRepository(scope, { path, isGit: true, spaceId: null })
        : undefined;
      if (added) {
        onClose();
        onAdded(added);
      }
    } catch (cause) {
      setError(failureText(cause));
    } finally {
      setBusy(false);
    }
  };

  const shown = step && steps[step];
  return (
    <Dialog open onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent layout="scroll" placement="top">
        <DialogHeader>
          <div className="flex min-w-0 items-center gap-2">
            {shown ? (
              <IconButton
                label="Back to sources"
                disabled={busy}
                onClick={() => setStep(undefined)}
              >
                <ArrowLeft />
              </IconButton>
            ) : null}
            <DialogTitle>{shown?.title ?? "Add project"}</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody>
          {shown ? (
            <div className="flex min-w-0 flex-col gap-4" aria-busy={busy}>
              <Field label={shown.field}>
                <Input
                  key={step}
                  autoFocus
                  value={typed}
                  placeholder={shown.placeholder}
                  disabled={busy}
                  onChange={(event) => {
                    setTyped(event.target.value);
                    setError("");
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.repeat && !event.nativeEvent.isComposing)
                      void submit();
                  }}
                />
              </Field>
              {error ? <FieldError message={error} /> : null}
            </div>
          ) : (
            <ProjectSourcePicker
              purpose="project"
              allowLocal
              initialQuery={query}
              onSelect={choose}
            />
          )}
        </DialogBody>
        {shown ? (
          <DialogFooter start={busy ? <Spinner label={shown.submit} /> : undefined}>
            <Button
              variant="primary"
              disabled={busy || !typed.trim()}
              onClick={() => void submit()}
            >
              {shown.submit}
            </Button>
          </DialogFooter>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
