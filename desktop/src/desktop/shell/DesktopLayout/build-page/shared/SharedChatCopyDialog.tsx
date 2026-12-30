import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useNavigate } from "react-router-dom";
import {
  AgentLogo,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  Label,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import type { TerminalAgentId } from "@/features/agents";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { errorText } from "@/shared/lib/format";
import { hasChat, OFFERED_ENGINES } from "@misty/work/engines/engine_names";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { isSimpleBranch } from "@misty/work/workspaces/worktree_names";
import type { SharedChat, SharedTurn, SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import {
  addLocalRepository,
  useRepositoryRegistry,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { pickWorkspaceFolder } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_folder";
import {
  copySharedChatToBuild,
  defaultSharedCopyBranch,
  defaultSharedCopyTitle,
  type SharedCopyResult,
} from "./shared_copy_to_build";
import type { SpacePeople } from "./shared_people";

const PICK_ANOTHER_FOLDER = "__pick_folder__";

export interface SharedChatCopyDialogProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  account: string;
  scope: string;
  userId: string;
  spaceName?: string;
  workspace: SharedWorkspace;
  chat: SharedChat;
  turns: readonly SharedTurn[];
  people: SpacePeople;
  /** Local folder path if the user already has a checkout on this computer. */
  joinedFolder?: string;
  /** Optional custom provenance header for read-only shared Build chats. */
  provenance?: string;
  /** Called after the private Build thread is created. */
  onCopied?(result: SharedCopyResult): void;
}

function validBranch(branch: string): boolean {
  const trimmed = branch.trim();
  return (
    trimmed.length > 0 &&
    trimmed.length <= 160 &&
    trimmed.split("/").every((segment) => isSimpleBranch(segment))
  );
}

/**
 * Copies a shared workspace chat into a new private Build thread owned solely by the current
 * user, seeded with a snapshot of the conversation so they can continue privately.
 */
export function SharedChatCopyDialog({
  open,
  onOpenChange,
  account,
  scope,
  userId,
  spaceName,
  workspace,
  chat,
  turns,
  people,
  joinedFolder,
  provenance,
  onCopied,
}: SharedChatCopyDialogProps) {
  const navigate = useNavigate();
  const repositories = useRepositoryRegistry(scope);
  const visibleRepos = useMemo(() => repositories.filter((repo) => !repo.hidden), [repositories]);
  const offeredEngines = useMemo(() => OFFERED_ENGINES.filter(hasChat), []);
  const defaultEngine = useMemo((): TerminalAgentId => {
    const match = offeredEngines.find((id) => id === workspace.engine_id);
    return (match ?? offeredEngines[0] ?? "claude") as TerminalAgentId;
  }, [offeredEngines, workspace.engine_id]);

  const [title, setTitle] = useState("");
  const [folderId, setFolderId] = useState("");
  const [checkoutMode, setCheckoutMode] = useState<"local" | "worktree">("local");
  const [branch, setBranch] = useState("");
  const [engine, setEngine] = useState<TerminalAgentId>(defaultEngine);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const wasOpenRef = useRef(false);

  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!justOpened) return;
    const initialTitle = defaultSharedCopyTitle(chat.title, workspace.name);
    const matched = joinedFolder
      ? visibleRepos.find((repo) => repo.path === joinedFolder)
      : undefined;
    setTitle(initialTitle);
    setFolderId(matched?.id ?? visibleRepos[0]?.id ?? "");
    setCheckoutMode("local");
    setBranch(defaultSharedCopyBranch(chat.title || workspace.name));
    setEngine(defaultEngine);
    setError("");
    setBusy(false);
  }, [chat.title, defaultEngine, joinedFolder, open, visibleRepos, workspace.name]);

  const selectedRepo = useMemo(
    () => visibleRepos.find((repo) => repo.id === folderId) ?? visibleRepos[0],
    [folderId, visibleRepos],
  );

  const isLocalFolder = Boolean(selectedRepo && !parseRemoteFolder(selectedRepo.path));
  const canWorktree = Boolean(selectedRepo?.isGit && isLocalFolder);
  const wantsWorktree = canWorktree && checkoutMode === "worktree";
  const branchOk = !wantsWorktree || validBranch(branch);

  const visibleTurnCount = useMemo(
    () =>
      turns.filter(
        (turn) =>
          turn.state !== "queued" && !(turn.state === "canceled" && !turn.started_at && !turn.turn),
      ).length,
    [turns],
  );

  const engineOptions = useMemo(
    () =>
      offeredEngines.map((id) => ({
        value: id,
        label: engineDisplayName(id),
        icon: <AgentLogo agent={id} />,
      })),
    [offeredEngines],
  );

  const chooseFolder = async (value: string) => {
    setError("");
    if (value !== PICK_ANOTHER_FOLDER) {
      setFolderId(value);
      return;
    }
    try {
      const picked = await pickWorkspaceFolder(
        account,
        workspace.space_id,
        () => true,
        "Choose a folder for your private copy",
      );
      if (!picked) return;
      const added = addLocalRepository(scope, {
        path: picked.path,
        isGit: Boolean(picked.git),
        spaceId: null,
      });
      if (added) setFolderId(added.id);
    } catch (cause) {
      setError(errorText(cause));
    }
  };

  const canSubmit = Boolean(selectedRepo && engine && branchOk && !busy);

  const submit = async () => {
    if (!canSubmit || !selectedRepo) return;
    setError("");
    setBusy(true);
    try {
      const result = await copySharedChatToBuild({
        account,
        scope,
        userId,
        source: { workspace, chat, turns, people, spaceName, provenance },
        target: {
          title: title.trim() || defaultSharedCopyTitle(chat.title, workspace.name),
          folderId: selectedRepo.id,
          folderPath: selectedRepo.path,
          folderName: selectedRepo.name,
          checkoutMode: wantsWorktree ? "worktree" : "local",
          branch: wantsWorktree ? branch.trim() : undefined,
          baseBranch: workspace.base_branch || undefined,
          engine,
        },
      });
      notify({ message: "Copied to a private Build thread." });
      onOpenChange(false);
      onCopied?.(result);
      navigate(result.path);
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleKeyDown = (event: KeyboardEvent) => {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter" && canSubmit) {
      event.preventDefault();
      void submit();
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && busy) return;
        onOpenChange(next);
      }}
    >
      <DialogContent size="md" onKeyDown={handleKeyDown}>
        <DialogHeader>
          <DialogTitle>Copy chat to Build</DialogTitle>
          <DialogDescription>
            Start a private personal thread seeded with a snapshot of this shared chat. Nothing you
            do in the copy is shared back to {spaceName || "this Space"}.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="flex min-w-0 flex-col gap-3">
          <Field label="Title">
            <Input
              value={title}
              disabled={busy}
              onChange={(event) => {
                setTitle(event.target.value);
                if (error) setError("");
              }}
              placeholder={defaultSharedCopyTitle(chat.title, workspace.name)}
            />
          </Field>

          <Field
            label="Folder"
            hint={
              selectedRepo ? selectedRepo.path : "Choose a local folder for your private thread."
            }
          >
            <OptionSelect
              aria-label="Folder"
              placeholder="Choose a folder"
              value={selectedRepo?.id ?? ""}
              disabled={busy}
              options={[
                ...visibleRepos.map((repo) => ({ value: repo.id, label: repo.name })),
                { value: PICK_ANOTHER_FOLDER, label: "Choose another folder…" },
              ]}
              onValueChange={(value) => void chooseFolder(value)}
            />
          </Field>

          {canWorktree ? (
            <div className="grid gap-1.5">
              <Label>Checkout</Label>
              <ChoiceGroup
                label="Checkout"
                value={checkoutMode}
                disabled={busy}
                onChange={(next) => {
                  setCheckoutMode(next);
                  if (error) setError("");
                }}
                options={[
                  { value: "local", label: "Current folder" },
                  { value: "worktree", label: "New worktree" },
                ]}
              />
            </div>
          ) : null}

          {wantsWorktree ? (
            <Field
              label="Branch name"
              hint="Creates an isolated worktree under .worktrees"
              error={
                branch.trim() && !branchOk
                  ? "Use letters, numbers, dots, dashes, underscores, or slashes."
                  : undefined
              }
            >
              <Input
                value={branch}
                disabled={busy}
                onChange={(event) => {
                  setBranch(event.target.value);
                  if (error) setError("");
                }}
                placeholder="copy/my-branch"
              />
            </Field>
          ) : null}

          <Field label="Agent">
            <OptionSelect
              aria-label="Agent"
              value={engine}
              disabled={busy}
              options={engineOptions}
              onValueChange={(next) => {
                setEngine(next as TerminalAgentId);
                if (error) setError("");
              }}
            />
          </Field>

          <Text as="p" bare size="meta" tone="muted" wrap>
            {visibleTurnCount > 0
              ? `Copies ${visibleTurnCount} ${visibleTurnCount === 1 ? "turn" : "turns"} into your own private thread using your local sign-ins. The shared workspace stays untouched.`
              : "Starts an empty private thread in Build using your local sign-ins. The shared workspace stays untouched."}
          </Text>

          {error ? <FieldError message={error} /> : null}
          {busy ? <PaneLoading inline label="Creating private thread" /> : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!canSubmit} onClick={() => void submit()}>
            Copy
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
