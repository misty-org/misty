import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import { useSessionRegistry } from "@features/agents/sessions";
import { dropMachine } from "./machine/runPlace";
import { removeBuildThread, type BuildThread } from "./buildThreads";
import { ScriptTrustDialog, type ScriptTrustPrompt } from "./ScriptTrustDialog";
import { forgetSavedConversation } from "./workspaces/sessionSaving";
import {
  readWorktreeSettle,
  runWorktreeSettle,
  trustWorktreeSettle,
  type SettleScriptDescriptor,
} from "./worktreeSettle";
import { failureText, removeWorktree } from "./worktrees";

export { WorktreeBranchNameDialog } from "./WorktreeBranchDialog";

export function RenameBuildItemDialog({
  open,
  title,
  initialValue,
  onClose,
  onSave,
}: {
  open: boolean;
  title: string;
  initialValue: string;
  onClose(): void;
  onSave(nextName: string): void;
}) {
  const [value, setValue] = useState(initialValue);

  useEffect(() => {
    if (open) setValue(initialValue);
  }, [open, initialValue]);

  const submit = () => {
    const trimmed = value.trim();
    if (!trimmed) return;
    onSave(trimmed);
    onClose();
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="Name">
            <Input
              value={value}
              onChange={(event) => setValue(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submit();
                }
              }}
              autoFocus
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!value.trim()} onClick={submit}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface SettleFailureState {
  error: string;
  output: string;
  timedOut: boolean;
}

export function DeleteBuildThreadDialog({
  account,
  scope,
  thread,
  onClose,
}: {
  account: string;
  scope: string;
  thread: BuildThread | null;
  onClose(): void;
}) {
  const isWorktree = Boolean(
    thread &&
    (thread.worktreeMode === "worktree" || thread.worktreeMode === "machine") &&
    thread.checkoutPath !== thread.folderPath,
  );
  const [cleanWorktree, setCleanWorktree] = useState(true);
  const [needsForce, setNeedsForce] = useState(false);
  const [busy, setBusy] = useState(false);
  const [stage, setStage] = useState<"idle" | "settle" | "remove">("idle");
  const [error, setError] = useState<string | null>(null);
  const [settleInfo, setSettleInfo] = useState<SettleScriptDescriptor>();
  const [trustPrompt, setTrustPrompt] = useState<
    (ScriptTrustPrompt & { configRoot: string }) | null
  >(null);
  const [settleFailure, setSettleFailure] = useState<SettleFailureState | null>(null);
  const [settleDone, setSettleDone] = useState(false);

  useEffect(() => {
    setCleanWorktree(true);
    setNeedsForce(false);
    setBusy(false);
    setStage("idle");
    setError(null);
    setSettleInfo(undefined);
    setTrustPrompt(null);
    setSettleFailure(null);
    setSettleDone(false);
    if (!thread || !isWorktree) return;
    let active = true;
    void readWorktreeSettle(scope, thread.folderPath, thread.checkoutPath).then((info) => {
      if (active) setSettleInfo(info);
    });
    return () => {
      active = false;
    };
  }, [isWorktree, scope, thread]);

  const finishRemoval = async (force: boolean) => {
    if (!thread) return;
    setStage("remove");
    await dropMachine(thread);
    await removeWorktree(account, thread.checkoutPath, force);
    removeBuildThread(scope, thread.id);
    await forgetSavedConversation(account, thread.id).catch(() => undefined);
    useSessionRegistry.getState().archiveSession(thread.id);
    onClose();
  };

  const runSettleThenRemove = async (options: { force: boolean; skipSettle: boolean }) => {
    if (!thread || busy) return;
    setBusy(true);
    setError(null);
    setSettleFailure(null);
    try {
      if (isWorktree && cleanWorktree && account) {
        if (!options.skipSettle && !settleDone) {
          setStage("settle");
          const outcome = await runWorktreeSettle(account, thread.folderPath, thread.checkoutPath);
          if (outcome.needsTrust) {
            setTrustPrompt({
              repoPath: outcome.configRoot || thread.folderPath,
              configRoot: outcome.configRoot || thread.folderPath,
              file: outcome.sourceFile || "misty.json",
              sha256: outcome.sha256 || "",
              scriptName: "settle",
              command: outcome.command || "",
            });
            setBusy(false);
            setStage("idle");
            return;
          }
          if (outcome.ran && outcome.error) {
            const combined = [outcome.stdout.trim(), outcome.stderr.trim()]
              .filter(Boolean)
              .join("\n");
            setSettleFailure({
              error: outcome.error,
              output: combined,
              timedOut: outcome.timedOut,
            });
            setBusy(false);
            setStage("idle");
            return;
          }
          setSettleDone(true);
        }
        await finishRemoval(options.force);
        return;
      }
      await dropMachine(thread);
      removeBuildThread(scope, thread.id);
      await forgetSavedConversation(account, thread.id).catch(() => undefined);
      useSessionRegistry.getState().archiveSession(thread.id);
      onClose();
    } catch (cause) {
      const message = failureText(cause);
      setError(message);
      if (isWorktree && cleanWorktree && !options.force) {
        setNeedsForce(true);
      }
    } finally {
      setBusy(false);
      setStage("idle");
    }
  };

  const handleTrustAndRun = () => {
    if (!trustPrompt || !thread) return;
    const prompt = trustPrompt;
    setTrustPrompt(null);
    setBusy(true);
    void trustWorktreeSettle(
      scope,
      thread.folderPath,
      prompt.configRoot,
      prompt.file,
      prompt.sha256,
    )
      .then(() => {
        setBusy(false);
        return runSettleThenRemove({ force: false, skipSettle: false });
      })
      .catch((cause) => {
        setBusy(false);
        setError(failureText(cause));
      });
  };

  return (
    <>
      <Dialog open={Boolean(thread)} onOpenChange={(next) => !next && !busy && onClose()}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Delete “{thread?.title ?? "thread"}”?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <Text size="meta" tone="muted" wrap>
                This removes the thread from Build. Your repository files stay intact unless you
                choose to remove its isolated worktree below.
              </Text>
              {thread?.worktreeMode === "machine" ? (
                <Text size="meta" tone="muted" wrap>
                  Its own computer is removed too, with everything in it that isn’t in the chat’s
                  folder.
                </Text>
              ) : null}
              {isWorktree && thread ? (
                <label className="flex cursor-pointer items-start gap-2.5">
                  <Checkbox
                    checked={cleanWorktree}
                    disabled={busy}
                    onCheckedChange={(checked) => {
                      setCleanWorktree(checked === true);
                      setNeedsForce(false);
                      setSettleFailure(null);
                      setError(null);
                    }}
                  />
                  <Text size="meta" wrap>
                    Also remove worktree{thread.worktreeBranch ? ` (${thread.worktreeBranch})` : ""}
                  </Text>
                </label>
              ) : null}
              {isWorktree && cleanWorktree && settleInfo && !settleFailure ? (
                <Text size="caption" tone="muted" wrap>
                  {settleInfo.trusted
                    ? `Runs the cleanup script from ${settleInfo.file} first (60 s limit).`
                    : `Cleanup script in ${settleInfo.file} requires your trust before running (60 s limit).`}
                </Text>
              ) : null}
              {busy && stage === "settle" ? <PaneLoading inline label="Cleanup script" /> : null}
              {settleFailure ? (
                <div className="flex flex-col gap-2">
                  <FieldError message={settleFailure.error} />
                  {settleFailure.output ? (
                    <CodeBlock code={settleFailure.output} wrap copy={false} />
                  ) : null}
                  <Text size="caption" tone="muted" wrap>
                    You can cancel to inspect the worktree, or remove the worktree anyway.
                  </Text>
                </div>
              ) : null}
              {error ? <FieldError message={error} /> : null}
            </div>
          </DialogBody>
          <DialogFooter
            start={
              isWorktree && cleanWorktree && settleInfo && !settleInfo.trusted && !settleFailure ? (
                <Button
                  variant="quiet"
                  disabled={busy}
                  onClick={() => void runSettleThenRemove({ force: false, skipSettle: true })}
                >
                  Skip script
                </Button>
              ) : undefined
            }
          >
            <Button variant="secondary" disabled={busy} onClick={onClose}>
              Cancel
            </Button>
            {settleFailure ? (
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => void runSettleThenRemove({ force: needsForce, skipSettle: true })}
              >
                Remove anyway
              </Button>
            ) : needsForce ? (
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => void runSettleThenRemove({ force: true, skipSettle: true })}
              >
                Force remove
              </Button>
            ) : (
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => void runSettleThenRemove({ force: false, skipSettle: false })}
              >
                Delete
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <ScriptTrustDialog
        prompt={trustPrompt}
        busy={busy}
        onCancel={() => setTrustPrompt(null)}
        onTrustAndRun={handleTrustAndRun}
      />
    </>
  );
}
