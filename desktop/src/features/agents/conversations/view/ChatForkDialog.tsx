import { useEffect, useMemo, useState, type KeyboardEvent } from "react";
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
} from "@misty-ui/desktop";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@misty/agent-kit/engines/engineNames";
import { isSimpleBranch } from "@misty/core/workspaces/worktreeNames";
import { threadForkCapabilities, type ThreadForkCapabilities } from "@api/native/threadFork";
import { defaultForkBranch, defaultForkTitle } from "./forkTurns";

export interface ForkEngineOption {
  value: string;
  label: string;
}

export interface ForkHostOption {
  id: string;
  label: string;
  online: boolean;
}

export interface ForkRepositoryOption {
  id: string;
  name: string;
  path: string;
  isGit: boolean;
  executionHostId: string;
}

export interface ChatForkSubmitChoice {
  title: string;
  engine: string;
  hostId: string;
  folderId: string;
  repoPath: string;
  folderName: string;
  checkoutMode: "same" | "worktree";
  checkoutPath: string;
  branch?: string;
  sameCheckout: boolean;
}

export interface ChatForkDialogProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  sourceConversationId: string;
  sourceTitle: string;
  sourceEngine?: string;
  sourceFolder: string;
  sourceFolderId: string;
  sourceRepoPath: string;
  sourceRepoName: string;
  sourceIsGit: boolean;
  sourceBranch?: string;
  sourceHostId: string;
  hosts: readonly ForkHostOption[];
  repositories: readonly ForkRepositoryOption[];
  localEngineOptions: readonly ForkEngineOption[];
  onSubmit(choice: ChatForkSubmitChoice): Promise<void>;
}

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Couldn't fork this conversation.";
}

function validBranch(branch: string): boolean {
  const trimmed = branch.trim();
  return (
    trimmed.length > 0 &&
    trimmed.length <= 160 &&
    trimmed.split("/").every((segment) => isSimpleBranch(segment))
  );
}

export function ChatForkDialog({
  open,
  onOpenChange,
  sourceConversationId,
  sourceTitle,
  sourceEngine,
  sourceFolder,
  sourceFolderId,
  sourceRepoPath,
  sourceRepoName,
  sourceIsGit,
  sourceBranch,
  sourceHostId,
  hosts,
  repositories,
  localEngineOptions,
  onSubmit,
}: ChatForkDialogProps) {
  const fallbackEngine =
    sourceEngine || localEngineOptions[0]?.value || OFFERED_ENGINES[0] || "claude";
  const [title, setTitle] = useState("");
  const [engine, setEngine] = useState(fallbackEngine);
  const [hostId, setHostId] = useState(sourceHostId);
  const [checkoutMode, setCheckoutMode] = useState<"same" | "worktree">("same");
  const [branch, setBranch] = useState("");
  const [targetRepoId, setTargetRepoId] = useState(sourceFolderId);
  const [caps, setCaps] = useState<ThreadForkCapabilities | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    const initialTitle = defaultForkTitle(sourceTitle);
    setTitle(initialTitle);
    setEngine(fallbackEngine);
    setHostId(sourceHostId);
    setCheckoutMode("same");
    setBranch(defaultForkBranch(sourceTitle || "fork"));
    setTargetRepoId(sourceFolderId);
    setError("");
    setBusy(false);
  }, [fallbackEngine, open, sourceFolderId, sourceHostId, sourceTitle]);

  useEffect(() => {
    if (!open || !sourceEngine) {
      setCaps(null);
      return;
    }
    let active = true;
    void threadForkCapabilities(sourceConversationId, sourceEngine, sourceFolder)
      .then((result) => {
        if (active) setCaps(result);
      })
      .catch(() => {
        if (active) setCaps(null);
      });
    return () => {
      active = false;
    };
  }, [open, sourceConversationId, sourceEngine, sourceFolder]);

  const sameHost = hostId === sourceHostId;

  const hostRepos = useMemo(
    () => repositories.filter((repo) => repo.executionHostId === hostId),
    [hostId, repositories],
  );

  useEffect(() => {
    if (!open) return;
    if (sameHost) {
      setTargetRepoId(sourceFolderId);
      return;
    }
    setCheckoutMode("same");
    setTargetRepoId((current) =>
      hostRepos.some((repo) => repo.id === current) ? current : (hostRepos[0]?.id ?? ""),
    );
  }, [hostRepos, open, sameHost, sourceFolderId]);

  const engineOptions = useMemo(() => {
    const option = (value: string, label: string) => ({
      value,
      label,
      icon: <AgentLogo agent={value} />,
    });
    const base =
      sameHost && localEngineOptions.length > 0
        ? localEngineOptions.map((opt) => option(opt.value, opt.label))
        : OFFERED_ENGINES.map((id) => option(id, ENGINE_NAMES[id]));
    if (engine && !base.some((opt) => opt.value === engine))
      base.unshift(option(engine, ENGINE_NAMES[engine as keyof typeof ENGINE_NAMES] ?? engine));
    return base;
  }, [engine, localEngineOptions, sameHost]);

  const hostOptions = useMemo(
    () =>
      hosts.map((host) => ({
        value: host.id,
        label: host.online ? host.label : `${host.label} (Offline)`,
        disabled: !host.online && host.id !== sourceHostId,
        reason: !host.online && host.id !== sourceHostId ? "This computer is offline." : undefined,
      })),
    [hosts, sourceHostId],
  );

  const selectedRepo = useMemo(() => {
    if (sameHost) {
      return (
        repositories.find((repo) => repo.id === sourceFolderId) ?? {
          id: sourceFolderId,
          name: sourceRepoName,
          path: sourceRepoPath,
          isGit: sourceIsGit,
          executionHostId: sourceHostId,
        }
      );
    }
    return hostRepos.find((repo) => repo.id === targetRepoId) ?? hostRepos[0];
  }, [
    hostRepos,
    repositories,
    sameHost,
    sourceFolderId,
    sourceHostId,
    sourceIsGit,
    sourceRepoName,
    sourceRepoPath,
    targetRepoId,
  ]);

  const canWorktree = Boolean(selectedRepo?.isGit) && (sameHost || hostId === "local");
  const wantsWorktree = canWorktree && checkoutMode === "worktree";
  const branchOk = !wantsWorktree || validBranch(branch);

  const continuationHint = useMemo(() => {
    if (!sameHost) {
      return "Uncommitted files stay on the original computer. The fork continues on the chosen computer with the transcript up to this reply.";
    }
    if (
      sourceEngine &&
      engine === sourceEngine &&
      caps?.hasNativeSession &&
      caps.supportsNativeFork &&
      (!wantsWorktree || caps.supportsCrossFolderNativeFork)
    ) {
      const label = ENGINE_NAMES[engine as keyof typeof ENGINE_NAMES] ?? engine;
      return `Uses ${label}'s native session fork from this reply.`;
    }
    return "Starts a fresh engine session seeded with the conversation history up to this reply.";
  }, [caps, engine, sameHost, sourceEngine, wantsWorktree]);

  const canSubmit = Boolean(selectedRepo && engine && branchOk && !busy);

  const submit = async () => {
    if (!canSubmit || !selectedRepo) return;
    setError("");
    setBusy(true);
    try {
      await onSubmit({
        title: title.trim() || defaultForkTitle(sourceTitle),
        engine,
        hostId,
        folderId: selectedRepo.id,
        repoPath: selectedRepo.path,
        folderName: selectedRepo.name,
        checkoutMode: wantsWorktree ? "worktree" : "same",
        checkoutPath: sameHost ? sourceFolder : selectedRepo.path,
        branch: wantsWorktree ? branch.trim() : undefined,
        sameCheckout: sameHost && !wantsWorktree,
      });
      onOpenChange(false);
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

  const sameLabel = sourceBranch ? `Current (${sourceBranch})` : "Current folder";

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
          <DialogTitle>Fork conversation</DialogTitle>
          <DialogDescription>
            Create a new thread continuing from this reply. The original conversation stays
            unchanged.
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
              placeholder={defaultForkTitle(sourceTitle)}
            />
          </Field>

          <Field label="Agent">
            <OptionSelect
              aria-label="Agent"
              value={engine}
              disabled={busy}
              options={engineOptions}
              onValueChange={(next) => {
                setEngine(next);
                if (error) setError("");
              }}
            />
          </Field>

          {hosts.length > 1 ? (
            <Field label="Computer">
              <OptionSelect
                aria-label="Computer"
                value={hostId}
                disabled={busy}
                options={hostOptions}
                onValueChange={(next) => {
                  setHostId(next);
                  if (error) setError("");
                }}
              />
            </Field>
          ) : null}

          {sameHost ? (
            canWorktree ? (
              <div className="grid gap-1.5">
                <Label>Workspace</Label>
                <ChoiceGroup
                  label="Workspace"
                  value={checkoutMode}
                  disabled={busy}
                  onChange={(next) => {
                    setCheckoutMode(next);
                    if (error) setError("");
                  }}
                  options={[
                    { value: "same", label: sameLabel },
                    { value: "worktree", label: "New worktree" },
                  ]}
                />
              </div>
            ) : (
              <div className="grid gap-1.5">
                <Label>Workspace</Label>
                <Text as="p" bare size="meta" tone="muted" wrap>
                  {sourceRepoName}
                </Text>
              </div>
            )
          ) : hostRepos.length > 0 ? (
            <Field
              label="Folder"
              hint="Choose a linked folder on the target computer for the forked thread."
            >
              <OptionSelect
                aria-label="Folder"
                value={selectedRepo?.id ?? ""}
                disabled={busy}
                options={hostRepos.map((repo) => ({ value: repo.id, label: repo.name }))}
                onValueChange={(next) => {
                  setTargetRepoId(next);
                  if (error) setError("");
                }}
              />
            </Field>
          ) : (
            <FieldError message="Link a folder on that computer in Build before forking there." />
          )}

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
                placeholder="fork/my-branch"
              />
            </Field>
          ) : null}

          <Text as="p" bare size="meta" tone="muted" wrap>
            {continuationHint}
          </Text>

          {error ? <FieldError message={error} /> : null}
          {busy ? <PaneLoading inline label="Creating forked thread" /> : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!canSubmit} onClick={() => void submit()}>
            Fork
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
