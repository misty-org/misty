import { useWorkspaceViewFocused } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { useRef, useState } from "react";
import { PRPrivateNotes, type PRLineNote } from "@misty-ui/desktop";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import type { usePrivateNotes } from "./useReviewNotebook";

export function PrivateDiffNotes({
  notes,
  repoLabel,
}: {
  notes: NonNullable<ReturnType<typeof usePrivateNotes>>;
  repoLabel?: string;
}) {
  const [draft, setDraft] = useState<{ text: string; rows: readonly PRLineNote[] }>();
  const open = useRef<(() => void) | null>(null);
  const focused = useWorkspaceViewFocused();
  // Keep the private thread and revision checks behind the existing draft action.
  useShortcutHandler(
    "workspace.review_notes",
    () => {
      if (!open.current) return false;
      try {
        notes.checkOwner();
      } catch {
        return false;
      }
      open.current();
    },
    focused && !!notes.items.length && !draft,
  );
  return (
    <>
      <PRPrivateNotes
        openRef={open}
        notes={notes.items}
        onCopy={async (rows) => navigator.clipboard.writeText(notes.prompt(rows))}
        onClear={notes.clear}
        onDraft={(rows) => {
          try {
            setDraft({ text: notes.prompt(rows), rows });
            return true;
          } catch {
            return false;
          }
        }}
      />
      {draft && (
        <WorkDraftDialog
          title="Private review draft"
          spaceId={notes.spaceId}
          checkout={notes.checkout}
          repoLabel={repoLabel}
          branch={notes.branch}
          prompt={draft.text}
          checkOwner={notes.checkOwner}
          beforeOpen={() => notes.verify(draft.rows)}
          onClose={() => setDraft(undefined)}
        />
      )}
    </>
  );
}
