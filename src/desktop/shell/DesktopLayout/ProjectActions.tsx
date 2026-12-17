// T3 ProjectActionsSettings and ProjectScriptEditor (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Command text stays in the local settings store.
// A person can copy a single reviewed command. This view never owns a PTY.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  Bug,
  CheckCheck,
  Copy,
  FlaskConical,
  Hammer,
  Pencil,
  Play,
  Plus,
  Settings2,
  Trash2,
} from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogBody,
  DialogFooter,
  Field,
  Input,
  MenuItem,
  OptionSelect,
  PaneLoading,
  Text,
  Textarea,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { DesktopSettingsRow as Row, DesktopSettingsSection as Section } from "@/features/settings";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isScriptConfigTrusted, trustScriptConfig } from "./workbench/script_trust";
import { ScriptTrustDialog, type ScriptTrustPrompt } from "./workbench/ScriptTrustDialog";
import { readWorkspaceFolder } from "./workbench/workspaces/workspace_folder";
import {
  actionFrom,
  actionKey,
  duplicate,
  icons,
  importableActions,
  maxActions,
  maxCommand,
  maxName,
  readActions,
  saveActions,
  type ProjectAction,
  type ProjectActionOwner,
} from "./project_actions";

const marks = {
  play: Play,
  test: FlaskConical,
  lint: CheckCheck,
  configure: Settings2,
  build: Hammer,
  debug: Bug,
};
const choices = icons.map((value) => ({
  value,
  label: value[0]!.toUpperCase() + value.slice(1),
  icon: marks[value],
}));
const blank: ProjectAction = { name: "", command: "", icon: "play" };
type Edit = { index?: number; initial: ProjectAction };
type State = { scope: string; rows: ProjectAction[] };
type Props = ProjectActionOwner & { onRevoked(): void };

interface RepoScriptSummary {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
  customScripts?: Record<string, string>;
}

function repoScriptsList(cfg: RepoScriptSummary | null): Array<{ name: string; command: string }> {
  if (!cfg) return [];
  const entries: Array<{ name: string; command: string }> = [];
  for (const key of ["setup", "dev", "settle"] as const) {
    const cmd = cfg.scripts?.[key]?.trim();
    if (cmd) entries.push({ name: key, command: cmd });
  }
  for (const [key, cmd] of Object.entries(cfg.customScripts ?? {})) {
    const trimmed = cmd.trim();
    if (trimmed) entries.push({ name: key, command: trimmed });
  }
  return entries;
}

function EditAction({
  edit,
  rows,
  close,
  submit,
}: {
  edit: Edit;
  rows: ProjectAction[];
  close(): void;
  submit(rows: ProjectAction[]): Promise<void>;
}) {
  const [draft, setDraft] = useState(edit.initial);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  async function save() {
    if (saving) return;
    let next: ProjectAction;
    try {
      next = actionFrom(draft);
    } catch (issue) {
      setError(issue instanceof Error ? issue.message : "Enter a valid project action.");
      return;
    }
    if (
      duplicate(
        rows.filter((_, i) => i !== edit.index),
        next,
      )
    ) {
      setError("An action already uses this name or command.");
      return;
    }
    const updated = rows.slice();
    updated[edit.index ?? updated.length] = next;
    setSaving(true);
    try {
      await submit(updated);
      close();
    } catch {
      setError("Couldn’t save. Copy your draft and reopen the project to check for other changes.");
    } finally {
      setSaving(false);
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !saving) close();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>
            {edit.index === undefined ? "Add project action" : "Edit project action"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          <Field label="Name">
            <Input
              autoFocus
              aria-label="Action name"
              value={draft.name}
              maxLength={maxName}
              disabled={saving}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
          </Field>
          <Field label="Icon">
            <OptionSelect
              aria-label="Action icon"
              value={draft.icon}
              options={choices}
              disabled={saving}
              onValueChange={(value) =>
                setDraft({ ...draft, icon: value as ProjectAction["icon"] })
              }
            />
          </Field>
          <Field label="Command">
            <Textarea
              rows={3}
              aria-label="Action command"
              value={draft.command}
              maxLength={maxCommand}
              spellCheck={false}
              autoComplete="off"
              disabled={saving}
              onChange={(e) => setDraft({ ...draft, command: e.target.value })}
            />
          </Field>
          <Text size="meta" tone="muted" wrap>
            Review the entire command. It’s saved for this checkout on this device. Leave out
            secrets.
          </Text>
          {error && (
            <Text size="meta" role="alert" tone="danger" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={saving} onClick={close}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={saving || !draft.name.trim() || !draft.command.trim()}
            onClick={() => void save()}
          >
            Save action
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ProjectActions(props: Props) {
  const { account, root, onRevoked } = props;
  const [state, setState] = useState<State | null>();
  const [refresh, retry] = useState(0);
  const [edit, setEdit] = useState<Edit>();
  const [imports, setImports] = useState<ProjectAction[] | null>();
  const [checking, setChecking] = useState(false);
  const [repoCfg, setRepoCfg] = useState<RepoScriptSummary | null>(null);
  const [trustPrompt, setTrustPrompt] = useState<ScriptTrustPrompt | null>(null);
  const [runningScript, setRunningScript] = useState<string | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const active = useRef(false);
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const { profile, spaceId, projectId } = props;
  useEffect(() => {
    let current = true;
    setState(undefined);
    void actionKey({ account, profile, spaceId, projectId, root })
      .then(async (scope) => {
        if (!current) return;
        const rows = await readActions(scope);
        if (current) setState({ scope, rows });
      })
      .catch(() => {
        if (current) setState(null);
      });
    return () => {
      current = false;
    };
  }, [account, profile, spaceId, projectId, root, refresh]);

  useEffect(() => {
    if (!hasTauriInternals() || !root) {
      setRepoCfg(null);
      return;
    }
    let current = true;
    void invoke<RepoScriptSummary | null>("project_misty_json_read", { folder: root })
      .then((cfg) => {
        if (current) setRepoCfg(cfg ?? null);
      })
      .catch(() => {
        if (current) setRepoCfg(null);
      });
    return () => {
      current = false;
    };
  }, [root, refresh]);

  async function authorized() {
    if (!active.current) return false;
    const folder = await readWorkspaceFolder(account, root).catch(() => undefined);
    if (!active.current) return false;
    if (!folder?.git) {
      onRevoked();
      return false;
    }
    return true;
  }
  async function inspect() {
    if (checking) return;
    setChecking(true);
    setImports(undefined);
    try {
      if (!(await authorized())) return;
      const candidates = await importableActions(props);
      if (active.current) setImports(candidates);
    } catch {
      if (active.current) setImports(null);
    } finally {
      if (active.current) setChecking(false);
    }
  }
  async function persist(rows: ProjectAction[]) {
    if (!state || !(await authorized())) throw Error("Checkout unavailable.");
    try {
      const saved = await saveActions(state.scope, state.rows, rows, () => active.current);
      if (active.current) setState({ scope: state.scope, rows: saved });
    } catch {
      throw Error("Couldn’t save the change. Reopen this project and try again.");
    }
  }
  async function copy(command: string) {
    if (!(await authorized())) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current) notify({ message: "Command copied." });
    } catch {
      if (active.current) notify({ message: "Couldn’t copy the command.", tone: "error" });
    }
  }
  async function executeRepoScript(scriptName: string) {
    setRunningScript(scriptName);
    try {
      await invoke<string>("project_misty_json_run", { folder: root, script: scriptName });
      if (active.current) notify({ message: `Ran ${scriptName}.` });
    } catch (error) {
      if (active.current) {
        notify({
          tone: "error",
          message: error instanceof Error ? error.message : String(error),
        });
      }
    } finally {
      if (active.current) setRunningScript(null);
    }
  }
  function requestRunRepoScript(scriptName: string, command: string) {
    if (!state || !repoCfg?.sha256) return;
    const file = repoCfg.sourceFile || "misty.json";
    if (isScriptConfigTrusted(state.scope, root, file, repoCfg.sha256)) {
      void executeRepoScript(scriptName);
    } else {
      setTrustPrompt({
        repoPath: root,
        file,
        sha256: repoCfg.sha256,
        scriptName,
        command,
      });
    }
  }
  if (state === undefined) return <PaneLoading label="Reading local actions" />;
  if (state === null)
    return (
      <Row label="Couldn’t open project actions">
        <Button variant="secondary" onClick={() => retry((i) => i + 1)}>
          Retry
        </Button>
      </Row>
    );
  const { rows } = state;
  const available = imports?.filter((item) => !duplicate(rows, item));
  const full = rows.length >= maxActions;
  return (
    <Section
      title="Project actions"
      description="Saved for this checkout on this device. Copy commands to run them yourself."
      action={{
        label: "Add project action",
        icon: Plus,
        disabled: full,
        onSelect: () => setEdit({ initial: blank }),
      }}
    >
      {rows.map((item, index) => {
        const Icon = marks[item.icon];
        return (
          <Row
            key={item.name}
            label={item.name}
            leading={<Icon />}
            description={
              <Text size="meta" tone="muted" wrap>
                {item.command}
              </Text>
            }
            menu={
              <>
                <MenuItem
                  icon={Pencil}
                  label="Edit action"
                  onSelect={() => setEdit({ index, initial: item })}
                />
                <MenuItem
                  icon={Trash2}
                  label="Delete action"
                  danger
                  onSelect={() =>
                    void confirm({
                      title: "Delete " + item.name + "?",
                      what: "Removes this command from this checkout’s local actions. The project file stays unchanged.",
                      onConfirm: () => persist(rows.filter((_, i) => i !== index)),
                    })
                  }
                />
              </>
            }
          >
            <Button
              icon={Copy}
              aria-label={"Copy " + item.name}
              variant="secondary"
              onClick={() => void copy(item.command)}
            >
              Copy
            </Button>
          </Row>
        );
      })}
      <Row
        label="Import from t3.json"
        description={
          full
            ? "The maximum is 50 saved actions."
            : imports === null
              ? "Check that t3.json contains single-line actions without embedded credentials."
              : available?.length === 0
                ? "No new actions in this checkout."
                : "Review commands individually. Automatic hooks, shortcuts and previews are skipped."
        }
      >
        <Button variant="secondary" disabled={checking || full} onClick={() => void inspect()}>
          Check file
        </Button>
      </Row>
      {!full &&
        available?.map((item, i) => (
          <Row
            label={item.name}
            key={i}
            indent
            description={
              <Text size="meta" tone="muted" wrap>
                {item.command}
              </Text>
            }
          >
            <Button
              variant="secondary"
              aria-label={"Review " + item.name}
              onClick={() => setEdit({ initial: item })}
            >
              Review
            </Button>
          </Row>
        ))}
      {repoScriptsList(repoCfg).map((script) => (
        <Row
          key={`repo-script:${script.name}`}
          label={`${script.name} (${repoCfg?.sourceFile ?? "misty.json"})`}
          leading={<Play />}
          description={
            <Text size="meta" tone="muted" wrap>
              {script.command}
            </Text>
          }
        >
          <Button
            icon={Play}
            variant="secondary"
            disabled={runningScript !== null}
            onClick={() => requestRunRepoScript(script.name, script.command)}
          >
            Run
          </Button>
        </Row>
      ))}
      {edit && (
        <EditAction edit={edit} rows={rows} close={() => setEdit(undefined)} submit={persist} />
      )}
      <ScriptTrustDialog
        prompt={trustPrompt}
        busy={runningScript !== null}
        onCancel={() => setTrustPrompt(null)}
        onTrustAndRun={() => {
          if (!trustPrompt || !state) return;
          const next = trustPrompt;
          trustScriptConfig(state.scope, next.repoPath, next.file, next.sha256);
          setTrustPrompt(null);
          void executeRepoScript(next.scriptName);
        }}
      />
      {dialog}
    </Section>
  );
}
