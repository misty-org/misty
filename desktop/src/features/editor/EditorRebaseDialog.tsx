import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EditorRebaseList,
  EmptyState,
  Field,
  Input,
  PaneLoading,
  Surface,
  Text,
  notify,
  type EditorRebaseEntry,
} from "@misty/ui";
import { GitBranch } from "lucide-react";
import type {
  ProjectAccessClient,
  ProjectGitMutationResult,
  ProjectGitRebaseStep,
} from "./project_access";

/**
 * Interactive Git rebase dialog built on `@misty/ui`'s `EditorRebaseList` (pointer drag +
 * Alt+Shift+Arrow reorder + pick/reword/edit/squash/fixup/drop). Saves a pinned recovery point
 * before rewriting history so Undo works afterwards.
 */
export function EditorRebaseDialog({
  open,
  initialOnto = "main",
  access,
  onClose,
  onComplete,
}: {
  open: boolean;
  initialOnto?: string;
  access: ProjectAccessClient;
  onClose(): void;
  onComplete(message: string, result?: ProjectGitMutationResult): void;
}) {
  const [onto, setOnto] = useState(initialOnto);
  const [entries, setEntries] = useState<EditorRebaseEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadPlan = useCallback(
    async (rev: string) => {
      const target = rev.trim();
      if (!target) return;
      setLoading(true);
      setError(null);
      try {
        const plan = await access.gitRebasePlan(target);
        setEntries(
          plan.map((step) => ({
            sha: step.sha,
            shortSha: step.shortSha,
            subject: step.subject,
            author: step.author,
            action: step.action,
            newMessage: step.newMessage,
          })),
        );
      } catch (err) {
        setEntries([]);
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [access],
  );

  useEffect(() => {
    if (!open) return;
    setOnto(initialOnto);
    void loadPlan(initialOnto);
  }, [initialOnto, loadPlan, open]);

  const handleStart = async () => {
    if (!onto.trim()) return;
    setRunning(true);
    setError(null);
    try {
      const steps: ProjectGitRebaseStep[] = entries.map((e) => ({
        sha: e.sha,
        shortSha: e.shortSha,
        subject: e.subject,
        author: e.author ?? "",
        action: e.action,
        newMessage: e.newMessage,
      }));
      const res = await access.gitRebaseStart(onto.trim(), steps);
      onComplete(res.outcome ?? `Rebased onto ${onto.trim()}.`, res);
      onClose();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setRunning(false);
    }
  };

  const droppedCount = entries.filter((e) => e.action === "drop").length;
  const squashedCount = entries.filter((e) => e.action === "squash" || e.action === "fixup").length;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !running && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Interactive rebase</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex items-end gap-2">
            <Field label="Rebase onto branch or commit" className="flex-1">
              <Input
                value={onto}
                onChange={(e) => setOnto(e.target.value)}
                placeholder="main or HEAD~5"
              />
            </Field>
            <Button
              variant="secondary"
              disabled={loading || running || !onto.trim()}
              onClick={() => void loadPlan(onto)}
            >
              Load commits
            </Button>
          </div>
          {error ? (
            <Text size="meta" tone="removed" wrap>
              {error}
            </Text>
          ) : null}
          {loading ? (
            <PaneLoading inline label="Read commits for rebase" />
          ) : entries.length === 0 ? (
            <EmptyState
              icon={GitBranch}
              title="No commits to replay"
              line={`There are no commits ahead of ${onto || "this target"}.`}
            />
          ) : (
            <div className="misty-scrollbar max-h-80 overflow-y-auto pr-1">
              <EditorRebaseList entries={entries} onChange={setEntries} disabled={running} />
            </div>
          )}
          <Surface tone="well" radius="md" className="px-3 py-2">
            <Text size="meta" tone="muted" wrap>
              Misty saves a pinned recovery point before starting so Undo restores your exact
              branch and working tree.
              {entries.length > 0
                ? ` Plan: ${entries.length} commit${entries.length === 1 ? "" : "s"}${
                    squashedCount > 0 ? `, ${squashedCount} folded` : ""
                  }${droppedCount > 0 ? `, ${droppedCount} dropped` : ""}.`
                : ""}
            </Text>
          </Surface>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={running} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={running || loading || !onto.trim() || entries.length === 0}
            onClick={() => void handleStart()}
          >
            Start rebase
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
