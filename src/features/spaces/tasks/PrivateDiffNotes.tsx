import { useWorkspaceViewFocused } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { useRef, useState } from "react";
import { PRPrivateNotes, type PRLineNote } from "@misty/ui";
import { ReviewAgentDraft } from "./ReviewAgentDraft";
import type { usePrivateNotes } from "./use_review_notebook";

export function PrivateDiffNotes({
  notes,
}: {
  notes: NonNullable<ReturnType<typeof usePrivateNotes>>;
}) {
  const [draft, setDraft] = useState<{ text: string; rows: readonly PRLineNote[] }>();
  const open = useRef<(() => void) | null>(null);
  const focused = useWorkspaceViewFocused();
  // Orca sourceControl.sendReviewNotes opens a selection menu. Keep the
  // private thread and revision checks behind the existing draft action.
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
        <ReviewAgentDraft
          title="Private review draft"
          spaceId={notes.spaceId}
          prompt={draft.text}
          checkOwner={notes.checkOwner}
          beforeOpen={() => notes.verify(draft.rows)}
          onClose={() => setDraft(undefined)}
        />
      )}
    </>
  );
}
