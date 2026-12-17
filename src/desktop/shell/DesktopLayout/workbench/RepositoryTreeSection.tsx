import { useState, type ReactNode } from "react";
import {
  Archive,
  Eye,
  EyeOff,
  FolderGit2,
  FolderOpen,
  FolderSearch,
  GitBranch,
  Moon,
  Pin,
  PinOff,
  Plus,
  RefreshCw,
  Server,
  SquareTerminal,
  Trash2,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  Field,
  IconButton,
  Input,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  Text,
  notify,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { pickPaths } from "@/shared/lib/file_pick";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { pickWorkspaceFolder, readWorkspaceFolder } from "./workspaces/workspace_folder";
import {
  requestWorkspace,
  toggleSleepingWorkspaces,
  updateLocalWorkspace,
  workspacePath,
  workspaceRouteId,
  type WorkspaceCatalog,
} from "./workspaces/catalog";
import { openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";
import type { WorkspaceView } from "@/features/app-windows";
import {
  addLocalRepository,
  removeLocalRepository,
  toggleRepositoryFolded,
  updateLocalRepository,
  type LocalRepositoryEntry,
} from "./repository_registry";
import { failureText, type LinkedRepository, type useWorktrees } from "./worktrees";

type Open = (view: WorkspaceView) => void;

export async function admitLocalFolder(account: string, scope: string, rawPath: string) {
  const path = rawPath.trim();
  if (!path) return;
  let isGit = false;
  let canonical = path;
  if (hasTauriInternals() && account) {
    try {
      const folder = await readWorkspaceFolder(account, path);
      canonical = folder.path;
      isGit = Boolean(folder.git);
    } catch (error) {
      if (failureText(error) === "That path isn't in a linked folder.") {
        notify({ message: "Use Add folder to grant Misty access to this folder." });
        return undefined;
      }
      isGit = false;
    }
  }
  return addLocalRepository(scope, { path: canonical, isGit });
}

export function CloneRepositoryDialog({
  open,
  account,
  scope,
  onClose,
  onCloned,
}: {
  open: boolean;
  account: string;
  scope: string;
  onClose(): void;
  onCloned(): void;
}) {
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    const trimmed = url.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    try {
      const result = await invoke<{ remote_key: string; path: string } | null>("repository_clone", {
        account,
        url: trimmed,
      });
      if (!result) return;
      if (result.path) {
        addLocalRepository(scope, { path: result.path, isGit: true });
      }
      setUrl("");
      onCloned();
      onClose();
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Clone repository</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Repository URL">
            <Input
              value={url}
              onChange={(event) => setUrl(event.target.value)}
              placeholder="https://github.com/org/repo.git"
              autoFocus
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button variant="primary" onClick={() => void submit()} disabled={busy || !url.trim()}>
            Clone
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function useRepositoryTreeSection({
  account,
  scope,
  repos,
  trees,
  treesBusy,
  onRefreshTrees,
  catalog,
  current,
  cards,
  onOpen,
  onVisitFolder,
  onCreateWorktree,
  onOpenClone,
  onPickHost,
}: {
  account: string;
  scope: string;
  repos: readonly LocalRepositoryEntry[];
  trees: ReturnType<typeof useWorktrees>["rows"];
  treesBusy: boolean;
  onRefreshTrees(): void;
  catalog: WorkspaceCatalog;
  current: WorkspaceView | undefined;
  cards: ReadonlyMap<string, WorkspaceCardInfo>;
  onOpen: Open;
  onVisitFolder(path: string, show?: boolean): Promise<void>;
  onCreateWorktree(repo: LinkedRepository): void;
  onOpenClone(): void;
  onPickHost?(repo: LocalRepositoryEntry): void;
}): WorkbenchSection {
  const desktop = hasTauriInternals();
  const [showHidden, setShowHidden] = useState(false);
  const visibleRepos = [...repos]
    .filter((repo) => showHidden || !repo.hidden)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name));
  const treesByRepo = new Map(trees.map((row) => [row.id, row]));
  const activeWorkspaceId = workspaceRouteId(current?.route);

  async function pickFolder() {
    if (!desktop) return;
    try {
      const folder = await pickWorkspaceFolder(
        account,
        null,
        () => true,
        "Choose a project folder",
      );
      if (!folder) return;
      addLocalRepository(scope, { path: folder.path, isGit: Boolean(folder.git) });
      onRefreshTrees();
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    }
  }

  async function discoverNested() {
    if (!desktop) return;
    try {
      const [root] = await pickPaths({
        folders: true,
        title: "Choose a folder to scan for Git repositories",
      });
      if (!root) return;
      const found = await invoke<Array<{ absolute_path: string; name?: string }>>(
        "repository_discover_repos",
        { root },
      );
      let added = 0;
      for (const item of found ?? []) {
        if (item?.absolute_path) {
          addLocalRepository(scope, { path: item.absolute_path, name: item.name, isGit: true });
          added += 1;
        }
      }
      onRefreshTrees();
      notify({
        message: added
          ? `Added ${added} discovered ${added === 1 ? "repository" : "repositories"}.`
          : "No Git repositories found inside that folder.",
      });
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    }
  }

  const rows: WorkbenchRow[] = [];
  for (const repo of visibleRepos) {
    const repoTrees = treesByRepo.get(repo.id);
    const worktrees = repoTrees?.worktrees ?? [];
    const hasChildren = repo.isGit && worktrees.length > 0;
    const expanded = !repo.folded;

    const repoActions = (): ReactNode => (
      <>
        {repo.isGit && (
          <MenuItem
            icon={GitBranch}
            label="New worktree"
            onSelect={() => onCreateWorktree({ id: repo.id, name: repo.name, path: repo.path })}
          />
        )}
        <MenuItem
          icon={SquareTerminal}
          label="Open in Terminal"
          onSelect={() => void onVisitFolder(repo.path)}
        />
        <MenuItem
          icon={FolderOpen}
          label="Show in folder"
          onSelect={() => void onVisitFolder(repo.path, true)}
        />
        {onPickHost && (
          <MenuItem
            icon={Server}
            label="Execution host"
            onSelect={() => onPickHost(repo)}
          />
        )}
        <MenuSeparator />
        <MenuItem
          icon={repo.pinned ? PinOff : Pin}
          label={repo.pinned ? "Unpin repository" : "Pin repository"}
          onSelect={() => updateLocalRepository(scope, repo.id, { pinned: !repo.pinned })}
        />
        <MenuItem
          icon={repo.hidden ? Eye : EyeOff}
          label={repo.hidden ? "Show repository" : "Hide repository"}
          onSelect={() => updateLocalRepository(scope, repo.id, { hidden: !repo.hidden })}
        />
        <MenuItem
          icon={Trash2}
          label="Remove from list"
          onSelect={() => removeLocalRepository(scope, repo.id)}
        />
      </>
    );

    const hostTag =
      repo.executionHostId && repo.executionHostId !== "local"
        ? repo.executionHostId.replace(/^(?:ssh|device):/, "")
        : undefined;
    rows.push({
      id: `repo:${repo.id}`,
      title: repo.name,
      detail: hostTag
        ? hostTag
        : repo.isGit
          ? worktrees.length
            ? `${worktrees.length}`
            : undefined
          : "Folder",
      keywords: repo.path,
      icon: repo.isGit ? <FolderGit2 /> : <FolderOpen />,
      foldable: hasChildren
        ? { open: expanded, onToggle: () => toggleRepositoryFolded(scope, repo.id) }
        : undefined,
      onOpen: () => {
        if (desktop) {
          requestWorkspace.run(scope, { kind: "new", folder: repo.path, suggestedName: repo.name });
        } else {
          void onVisitFolder(repo.path);
        }
      },
      actions: repoActions,
    });

    if (hasChildren && expanded) {
      for (const tree of worktrees) {
        const branch =
          tree.branch?.replace(/^refs\/heads\//, "") ||
          (tree.detached ? "Detached HEAD" : tree.bare ? "Bare repository" : "Worktree");
        const matched = catalog.items.find(
          (item) =>
            !item.archived &&
            (catalog.showSleeping || !item.sleeping) &&
            cards.get(item.id)?.path === tree.path,
        );
        if (matched?.sleeping && !catalog.showSleeping) continue;
        const card = matched ? cards.get(matched.id) : undefined;
        const running = Boolean(card?.sessions.some((session) => session.state === "working"));
        const waiting = Boolean(card?.sessions.some((session) => session.state === "blocked"));
        const statusDot: WorkbenchRow["statusDot"] = running
          ? "running"
          : waiting
            ? "waiting"
            : matched?.status === "completed"
              ? "done"
              : matched
                ? "idle"
                : undefined;
        const sessionCount = card?.sessions.length ?? 0;
        const trailingBadge =
          sessionCount > 0 ? (
            <Badge tone={running ? "blue" : waiting ? "amber" : undefined}>{sessionCount}</Badge>
          ) : undefined;
        const terminal = !tree.prunable && !tree.bare;
        rows.push({
          id: `tree:${repo.id}:${tree.path}`,
          depth: 1,
          title: branch,
          detail: tree.main ? "default" : tree.prunable ? "prunable" : undefined,
          keywords: `${repo.name} ${tree.path}`,
          icon: <GitBranch />,
          current: Boolean(matched && matched.id === activeWorkspaceId),
          statusDot,
          trailingBadge,
          onOpen: (event) => {
            if (matched) {
              openSidebarRoute(workspacePath(null, matched.id), onOpen, event);
            } else if (terminal && desktop) {
              requestWorkspace.run(scope, {
                kind: "new",
                folder: tree.path,
                suggestedName: `${repo.name}, ${branch}`,
              });
            } else {
              void onVisitFolder(tree.path, !terminal);
            }
          },
          actions: () => (
            <>
              {terminal && (
                <MenuItem
                  icon={SquareTerminal}
                  label="Open in Terminal"
                  onSelect={() => void onVisitFolder(tree.path)}
                />
              )}
              <MenuItem
                icon={FolderOpen}
                label="Show in folder"
                onSelect={() => void onVisitFolder(tree.path, true)}
              />
              {matched && (
                <>
                  <MenuSeparator />
                  <MenuItem
                    icon={Moon}
                    label={matched.sleeping ? "Wake workspace" : "Sleep workspace"}
                    onSelect={() =>
                      updateLocalWorkspace(scope, matched.id, { sleeping: !matched.sleeping })
                    }
                  />
                  <MenuItem
                    icon={Archive}
                    label="Archive workspace"
                    onSelect={() => updateLocalWorkspace(scope, matched.id, { archived: true })}
                  />
                </>
              )}
            </>
          ),
        });
      }
    }
  }

  const errors = trees.filter((row) => row.error);
  return {
    id: "projects",
    title: "Projects",
    tools: (
      <>
        <IconButton label="Refresh projects" disabled={treesBusy} onClick={onRefreshTrees}>
          <RefreshCw />
        </IconButton>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton label="Add project">
              <Plus />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <MenuItem icon={FolderOpen} label="Add folder" onSelect={() => void pickFolder()} />
            <MenuItem icon={FolderGit2} label="Clone repository" onSelect={onOpenClone} />
            <MenuItem
              icon={FolderSearch}
              label="Discover nested repos"
              onSelect={() => void discoverNested()}
            />
            <MenuSeparator />
            <MenuCheckItem
              label="Show sleeping worktrees"
              checked={Boolean(catalog.showSleeping)}
              onCheckedChange={() => toggleSleepingWorkspaces(scope)}
            />
            <MenuCheckItem
              label="Show hidden projects"
              checked={showHidden}
              onCheckedChange={setShowHidden}
            />
          </DropdownMenuContent>
        </DropdownMenu>
      </>
    ),
    empty:
      rows.length || errors.length ? undefined : treesBusy ? (
        <PaneLoading inline label="Loading projects" />
      ) : (
        "Add a folder or clone a repository"
      ),
    notice: errors.length
      ? errors.map((row) => (
          <Text key={row.id} size="meta" tone="muted" className="px-2" wrap>
            {row.name} — {row.error}
          </Text>
        ))
      : undefined,
    rows,
  };
}
