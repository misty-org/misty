import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  IconButton,
  ListRow,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { useAgentReviewStore, type AgentReview } from "@misty/work/project/agentReviewStore";
import { appendWorkDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workDraft";
import { FileNameIcon } from "@/features/file-access";
import {
  keepAgentEdits,
  refreshReviews,
  reviewsIn,
  undoAgentEdits,
  watchRunsElsewhere,
} from "./agentReviews";
import type { EditorOwner } from "./workspaceDrafts";
import { useFileTarget } from "./workspaceFileTarget";

const what = (review: AgentReview) =>
  review.base === null
    ? "New file"
    : review.text === null
      ? "Deleted"
      : `${review.changes} ${review.changes === 1 ? "change" : "changes"}`;

/** The files in this workspace that agents changed and nobody has looked at, under the code. */
export function AgentReviewFiles({
  owner,
  active,
  onOpen,
}: {
  owner: EditorOwner;
  /** The file on screen. It has its own bar, so it isn't listed when it is the only one. */
  active?: string;
  onOpen(relative: string): void;
}) {
  const reviews = useAgentReviewStore((state) => state.reviews);
  const files = useMemo(() => reviewsIn(reviews, owner), [reviews, owner]);
  const [shown, setShown] = useState(false);
  const [busy, setBusy] = useState(false);
  const [noting, setNoting] = useState<{ relative: string; summary: string } | null>(null);
  const [noteText, setNoteText] = useState("");
  const [noteError, setNoteError] = useState<string>();
  const any = files.length > 0;

  useEffect(() => watchRunsElsewhere(owner.root), [owner.root]);

  useEffect(() => {
    if (!any) return;
    const refresh = () => void refreshReviews(owner, useAgentReviewStore.getState().reviews);
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [any, owner]);

  if (!files.some(({ relative }) => relative !== active)) return null;

  const undo = async (list: typeof files) => {
    setBusy(true);
    const failed: string[] = [];
    let reason = "";
    for (const { relative } of list)
      await undoAgentEdits(owner, relative).catch((error: unknown) => {
        failed.push(relative);
        reason = error instanceof Error ? error.message : String(error);
      });
    setBusy(false);
    if (failed.length)
      notify({
        tone: "error",
        message:
          failed.length === 1
            ? `Couldn’t undo ${failed[0]}. ${reason}`
            : `Couldn’t undo ${failed.length} files. They are still listed.`,
      });
  };

  const submitNote = () => {
    if (!noting || !noteText.trim()) return;
    const formatted = [
      `Review of ${JSON.stringify(noting.relative)} (${noting.summary})`,
      noteText.trim(),
    ].join("\n\n");
    try {
      appendWorkDraft(owner.workspaceId, formatted);
      useFileTarget.getState().source?.run?.("agent");
      notify({ message: "Added review note to composer draft." });
      setNoting(null);
      setNoteText("");
      setNoteError(undefined);
    } catch (cause) {
      const message =
        cause instanceof Error && cause.message
          ? cause.message
          : "Couldn’t add review note to composer draft.";
      setNoteError(message);
      notify({ tone: "error", message });
    }
  };

  return (
    <Surface
      tone="card"
      edge="hairline"
      className="flex max-h-[40%] shrink-0 flex-col border-x-0 border-b-0"
    >
      <div className="flex shrink-0 items-center gap-1.5 px-3 py-1.5">
        <IconButton
          label={shown ? "Hide files to review" : "Show files to review"}
          aria-expanded={shown}
          onClick={() => setShown((value) => !value)}
        >
          {shown ? <ChevronDown /> : <ChevronUp />}
        </IconButton>
        <Text size="meta" weight="medium" tone="bright" className="min-w-0 flex-1">
          {files.length === 1 ? "1 file to review" : `${files.length} files to review`}
        </Text>
        <Button size="sm" variant="quiet" disabled={busy} onClick={() => void undo(files)}>
          Undo all files
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() => files.forEach(({ relative }) => keepAgentEdits(owner, relative))}
        >
          Keep all files
        </Button>
      </div>
      {shown ? (
        <div className="min-h-0 overflow-y-auto px-2 pb-1.5">
          {files.map((file) => (
            <ListRow
              key={file.relative}
              leading={<FileNameIcon name={file.relative.split("/").pop() ?? file.relative} />}
              label={file.relative}
              description={what(file.review)}
              selected={file.relative === active}
              onOpen={file.review.text === null ? undefined : () => onOpen(file.relative)}
              trailing={
                <div className="flex items-center gap-1">
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    aria-label={`Add note on ${file.relative}`}
                    onClick={() => {
                      setNoting({ relative: file.relative, summary: what(file.review) });
                      setNoteText("");
                      setNoteError(undefined);
                    }}
                  >
                    Note
                  </Button>
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    aria-label={`Undo ${file.relative}`}
                    onClick={() => void undo([file])}
                  >
                    Undo
                  </Button>
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    aria-label={`Keep ${file.relative}`}
                    onClick={() => keepAgentEdits(owner, file.relative)}
                  >
                    Keep
                  </Button>
                </div>
              }
            />
          ))}
        </div>
      ) : null}
      {noting ? (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) {
              setNoting(null);
              setNoteError(undefined);
            }
          }}
        >
          <DialogContent size="md">
            <DialogHeader>
              <DialogTitle>Review note</DialogTitle>
            </DialogHeader>
            <DialogBody className="grid min-w-0 gap-3">
              <Text size="meta" tone="muted" wrap>
                {`${noting.relative}, ${noting.summary.toLowerCase()}`}
              </Text>
              <Field label="Comment">
                <Textarea
                  aria-label="Comment"
                  rows={3}
                  autoFocus
                  placeholder={`Note on ${noting.relative}`}
                  value={noteText}
                  onChange={(event) => {
                    setNoteText(event.target.value);
                    setNoteError(undefined);
                  }}
                />
              </Field>
              <Text size="meta" tone="muted" wrap>
                Added to the composer draft. Nothing is sent until you send it.
              </Text>
              {noteError ? (
                <Text role="alert" tone="danger" size="control" wrap>
                  {noteError}
                </Text>
              ) : null}
            </DialogBody>
            <DialogFooter>
              <Button variant="quiet" onClick={() => setNoting(null)}>
                Cancel
              </Button>
              <Button variant="primary" disabled={!noteText.trim()} onClick={submitNote}>
                Add to draft
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
    </Surface>
  );
}
