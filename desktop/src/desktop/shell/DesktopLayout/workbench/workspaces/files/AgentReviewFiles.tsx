import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { Button, IconButton, ListRow, Surface, Text, notify } from "@misty/ui";
import { useAgentReviewStore, type AgentReview } from "@misty/work/project/agent_review_store";
import { FileNameIcon } from "@/features/files";
import {
  keepAgentEdits,
  refreshReviews,
  reviewsIn,
  undoAgentEdits,
  watchRunsElsewhere,
} from "./agent_reviews";
import type { EditorOwner } from "./workspace_drafts";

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
    </Surface>
  );
}
