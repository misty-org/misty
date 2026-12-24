import {
  WorktreeBranchFields,
  useWorktreeCreation,
} from "@/desktop/shell/DesktopLayout/workbench/WorktreeBranchFields";
import { useWorkspaceStart, type WorkspaceStart } from "./workspace_start";
import { hasWorkspaceDraft } from "./files/workspace_drafts";
import { useLayoutEffect, useRef, useState } from "react";
import { FolderOpen, FolderGit2, Server, X } from "lucide-react";
import {
  Button,
  Field,
  FieldError,
  ActionBar,
  PaneLoading,
  OptionSelect,
  Text,
  WorkspaceComposer,
  WorkspaceBranchChoice,
  type WorkspaceDraft,
  type WorkspaceEntry,
  type WorkspaceProject,
} from "@misty/ui";
import { useProjectRepositoryStore } from "@/features/spaces";
import {
  addWorktree,
  allowedWorkspaceRef,
  failureText,
  worktreeFolderName,
  worktreePath,
  useWorktrees,
} from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import {
  folderSourceName,
  lastSegment,
  pickFolderElsewhere,
  pickWorkspaceFolder,
  readWorkspaceFolder,
  useVerifiedFolder,
  useWorkspaceFolder,
} from "./workspace_folder";

import { hostOf, pathOf } from "@misty/work/project/remote_folder";
import { worktreesChanged } from "./catalog";

type CheckoutMode = "use" | "new" | "existing";
export function WorkspaceSetup({
  account,
  scope,
  spaceId,
  entries,
  projects,
  editing,
  suggestedName,
  initialStatus,
  initialProjectId,
  initialFolder,
  newWorktree,
  repositorySource,
  onClose,
  onSave,
}: {
  account: string;
  scope: string;
  spaceId: string | null;
  entries: readonly WorkspaceEntry[];
  projects: readonly WorkspaceProject[];
  editing?: WorkspaceEntry;
  suggestedName?: string;
  initialProjectId?: string;
  initialStatus?: WorkspaceDraft["status"];
  initialFolder?: string;
  newWorktree?: boolean;
  repositorySource?: { base?: string; branch: string };
  onClose(): void;
  onSave(draft: WorkspaceDraft, folder: string | undefined, start: WorkspaceStart): void;
}) {
  const saved = useWorkspaceFolder(scope, editing?.id);
  const [projectId, setProjectId] = useState(editing?.projectId ?? initialProjectId);
  const project = projects.find((item) => item.id === projectId);
  const projectPath = useProjectRepositoryStore((state) =>
    project && Object.hasOwn(state.byProjectId, project.id)
      ? state.byProjectId[project.id]
      : undefined,
  );
  const [picked, setPicked] = useState<string | null>();
  const path = picked === undefined ? (saved ?? initialFolder) : (picked ?? undefined);
  const [mode, setMode] = useState<CheckoutMode>(newWorktree ? "new" : "use");
  const [existingBranch, setExisting] = useState("");
  const [parent, setParent] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const current = () => mounted.current;
  const { folder, busy: checking, error: unavailable } = useVerifiedFolder(account, path);
  const git = folder?.git;
  const creation = useWorktreeCreation({
    account,
    path: git ? folder?.path : undefined,
    scope,
    newBranch: mode === "new",
    source: repositorySource,
  });
  const branch = mode === "existing" ? existingBranch : creation.branch;
  const branchReady =
    mode === "existing" ? allowedWorkspaceRef(branch.trim(), "existing") : creation.valid;
  const repo = folder && git ? [{ id: "workspace", name: git.repo_name, path: folder.path }] : [];
  const trees = useWorktrees(account, repo);
  const alternatives = trees.rows
    .flatMap((row) => row.worktrees)
    .filter((tree) => tree.path !== path && !tree.bare && !tree.prunable);
  const isolated = mode !== "use";
  const launch = useWorkspaceStart(scope, folder?.path, isolated);
  function changeFolder(next: string | null) {
    launch.reset();
    setPicked(next);
    setMode("use");
    setParent("");
    setError("");
    creation.reset();
    setExisting("");
  }
  async function pick(destination = false, elsewhere = false) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const chosen = elsewhere
        ? await pickFolderElsewhere(account, current)
        : await pickWorkspaceFolder(
            account,
            spaceId,
            current,
            destination ? "Choose a worktree parent folder" : undefined,
            destination ? hostOf(path) : undefined,
          );
      if (!chosen || !current()) return;
      if (destination) setParent(chosen.path);
      else changeFolder(chosen.path);
    } catch (cause) {
      if (current()) setError(failureText(cause));
    } finally {
      if (current()) setBusy(false);
    }
  }
  async function save(draft: WorkspaceDraft) {
    if (busy || (isolated && (!git || !branchReady || !parent))) return;
    if (
      editing &&
      (isolated || path !== saved || draft.projectId !== editing.projectId) &&
      hasWorkspaceDraft(scope, editing.id)
    ) {
      setError("Save or discard your edits before changing this workspace’s folder or project.");
      return;
    }
    if (!path || (path === saved && !isolated)) {
      onSave(draft, path, launch.start.value);
      return;
    }
    setBusy(true);
    setError("");
    try {
      const live = await readWorkspaceFolder(account, path);
      if (!current()) return;
      if (!isolated) {
        onSave(draft, path, launch.start.value);
        return;
      }
      if (!live.git) throw new Error("This folder is no longer a checkout.");
      // Both paths are checked again by the host. Only this explicit submit
      // may create a worktree. Closing or archiving never removes one.
      const created = await addWorktree(account, live.path, parent, branch.trim(), {
        newBranch: mode === "new",
        directory: worktreeFolderName(branch),
        base: mode === "new" ? creation.base.trim() : undefined,
      });
      worktreesChanged.run(scope);
      if (current()) onSave(draft, created.path, launch.start.value);
    } catch (cause) {
      if (current()) setError(failureText(cause));
    } finally {
      if (current()) setBusy(false);
    }
  }
  const location = (
    <div className="grid min-w-0 gap-2">
      <ActionBar
        label="Workspace folder"
        items={[
          {
            id: "choose",
            label: path ? "Change folder" : "Link folder",
            icon: FolderOpen,
            priority: 3,
            disabled: busy,
            onSelect: () => void pick(),
          },
          {
            id: "elsewhere",
            label: "Choose on another computer",
            icon: Server,
            priority: 2,
            disabled: busy,
            onSelect: () => void pick(false, true),
          },
          ...(projectPath && projectPath !== path
            ? [
                {
                  id: "project",
                  label: "Use project folder",
                  icon: FolderGit2,
                  priority: 2,
                  disabled: busy,
                  onSelect: () => changeFolder(projectPath),
                },
              ]
            : []),
          ...(path
            ? [
                {
                  id: "clear",
                  label: "Remove workspace folder",
                  icon: X,
                  priority: 1,
                  disabled: busy,
                  onSelect: () => changeFolder(null),
                },
              ]
            : []),
        ]}
      />
      {(busy || checking) && <PaneLoading inline label="Checking linked folder" />}
      {folder ? (
        <Text size="meta" tone="muted" wrap>
          {pathOf(folder.path)}
        </Text>
      ) : checking ? null : (
        <Text size="meta" tone="muted" wrap>
          {path
            ? "Folder unavailable. Choose another folder or remove this link."
            : "Optional. Linking a folder lets agents read and change its files."}
        </Text>
      )}
      {git && folder && (
        <>
          <Field label="Checkout">
            <OptionSelect
              disabled={busy}
              value={mode}
              onValueChange={(next) => {
                launch.reset();
                setError("");
                if (next === "new" || next === "existing" || next === "use") setMode(next);
                else {
                  const other = alternatives.find((tree) => "tree:" + tree.path === next);
                  if (other) changeFolder(other.path);
                }
              }}
              options={[
                { value: "use", label: git.branch ?? "Detached HEAD" },
                ...alternatives.map((tree) => ({
                  value: "tree:" + tree.path,
                  label: tree.branch?.replace(/^refs\/heads\//, "") || lastSegment(tree.path),
                })),
                { value: "new", label: "New worktree and branch" },
                { value: "existing", label: "New worktree on an existing branch" },
              ]}
            />
          </Field>
          {isolated && (
            <>
              {mode === "new" ? (
                <WorktreeBranchFields
                  key={JSON.stringify([account, folder.path])}
                  creation={creation}
                  disabled={busy}
                  label="New branch name"
                />
              ) : (
                <WorkspaceBranchChoice
                  key={JSON.stringify([account, folder.path])}
                  mode="existing"
                  disabled={busy}
                  value={existingBranch}
                  onChange={setExisting}
                  load={creation.load}
                  allowed={allowedWorkspaceRef}
                />
              )}
              <Button
                type="button"
                disabled={busy}
                icon={FolderOpen}
                onClick={() => void pick(true)}
              >
                Choose worktree parent
              </Button>
              <Text size="meta" tone="muted" wrap>
                {parent
                  ? pathOf(worktreePath(parent, worktreeFolderName(branch)))
                  : "The new worktree will be a child of this folder. Linking a new parent allows agents to access all its files."}
              </Text>
            </>
          )}
        </>
      )}
      {(error || unavailable) && <FieldError message={error || unavailable!} />}
    </div>
  );
  return (
    <WorkspaceComposer
      entries={entries}
      projects={projects}
      editing={editing}
      suggestedName={suggestedName}
      initialStatus={initialStatus}
      initialProjectId={initialProjectId}
      onProjectChange={(id) => {
        launch.reset();
        setProjectId(id);
      }}
      start={editing ? undefined : launch.start}
      sourceName={
        isolated
          ? branch.endsWith("/")
            ? undefined
            : branch.trim()
          : folder
            ? folderSourceName(folder)
            : undefined
      }
      location={location}
      onClose={onClose}
      busy={busy}
      canSave={
        (!path || !!folder || saved === path) && (!isolated || !!(git && parent && branchReady))
      }
      saveLabel={
        launch.label ??
        (isolated
          ? editing
            ? "Create worktree and save"
            : "Create worktree and workspace"
          : undefined)
      }
      onSave={(draft) => void save(draft)}
    />
  );
}
