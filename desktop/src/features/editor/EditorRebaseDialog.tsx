import { useCallback, useEffect, useRef, useState } from "react";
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
  type EditorRebaseEntry,
} from "@misty/ui";
import { GitBranch } from "lucide-react";
import type {
  ProjectAccessClient,
  ProjectGitActionPreview,
  ProjectGitRebaseStep,
} from "./project_access";
import type { GitActions } from "./use_git_actions";

/** Plan a rebase: reorder, reword, fold or drop commits before Git replays them. */
export function EditorRebaseDialog({
  open,
  initialOnto = "main",
  branch,
  access,
  git,
  onClose,
}: {
  open: boolean;
  initialOnto?: string;
  /** The branch to replay. The open one when missing. */
  branch?: string;
  access: ProjectAccessClient;
  git: GitActions;
  onClose(): void;
}) {
  const [onto, setOnto] = useState(initialOnto);
  /** What the commits on screen were read for. */
  const [planned, setPlanned] = useState("");
  const [preview, setPreview] = useState<ProjectGitActionPreview | null>(null);
  const [entries, setEntries] = useState<EditorRebaseEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef(0);
  const running = git.busy;

  const loadPlan = useCallback(
    async (rev: string) => {
      const target = rev.trim();
      if (!target) return;
      const mine = ++latest.current;
      setLoading(true);
      setError(null);
      try {
        const [plan, shown] = await Promise.all([
          access.gitRebasePlan(target, branch),
          access.gitPreviewAction({ kind: "rebase", onto: target, branch }),
        ]);
        if (mine !== latest.current) return;
        setEntries(plan);
        setPreview(shown);
        setPlanned(target);
      } catch (err) {
        if (mine !== latest.current) return;
        setEntries([]);
        setPreview(null);
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (mine === latest.current) setLoading(false);
      }
    },
    [access, branch],
  );

  useEffect(() => {
    if (!open) return;
    setOnto(initialOnto);
    void loadPlan(initialOnto);
  }, [initialOnto, loadPlan, open]);

  const handleStart = async () => {
    const steps: ProjectGitRebaseStep[] = entries.map((entry) => ({
      ...entry,
      author: entry.author ?? "",
      message: entry.message ?? entry.subject,
    }));
    const started = await git.run(
      async () => {
        const result = await access.gitRebaseStart(planned, steps, branch);
        return { said: result.outcome ?? `Rebased onto ${planned}.`, result };
      },
      { changesFiles: true },
    );
    if (started) onClose();
  };

  const droppedCount = entries.filter((e) => e.action === "drop").length;
  const squashedCount = entries.filter((e) => e.action === "squash" || e.action === "fixup").length;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !running && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>{preview?.title ?? "Rebase"}</DialogTitle>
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
              line={`${branch ?? "This branch"} has nothing that ${onto || "the target"} doesn’t have.`}
            />
          ) : (
            <div className="misty-scrollbar max-h-80 overflow-y-auto pr-1">
              <EditorRebaseList entries={entries} onChange={setEntries} disabled={running} />
            </div>
          )}
          {preview && entries.length > 0 ? (
            <Surface tone="well" radius="md" className="flex flex-col gap-1 px-3 py-2">
              {[preview.summary, ...preview.warnings].map((line) => (
                <Text key={line} size="meta" tone="muted" wrap>
                  {line}
                </Text>
              ))}
              {squashedCount + droppedCount > 0 ? (
                <Text size="meta" tone="muted" wrap>
                  {[
                    squashedCount > 0 && `${squashedCount} folded`,
                    droppedCount > 0 && `${droppedCount} dropped`,
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </Text>
              ) : null}
              {preview.blocked ? (
                <Text role="alert" size="control" tone="danger" wrap>
                  {preview.blocked}
                </Text>
              ) : null}
            </Surface>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={running} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={
              running ||
              loading ||
              // The list belongs to another target until it loads again.
              onto.trim() !== planned ||
              entries.length === 0 ||
              Boolean(preview?.blocked)
            }
            onClick={() => void handleStart()}
          >
            Start rebase
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
