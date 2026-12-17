// Adapted from Orca's ExternalFileChangeBanner and ExternalFileChangeCompareDialog.
// MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  notify,
  WorkspaceExternalChange,
  WorkspaceReloadedNotice,
  type WorkspaceDiskAction,
} from "@misty/ui";
import { confirmAction } from "@/shared/lib/confirm_action";
import {
  documentKey,
  editFile,
  normalizedText,
  resolveDraft,
  saveFile,
  useWorkspaceDrafts,
  type Draft,
  type EditorOwner,
} from "./workspace_drafts";
import type { useWorkspaceDisk } from "./use_workspace_disk";

type Choice = { draft: Draft; raw: string };
type ConflictProps = {
  owner: EditorOwner;
  path: string;
  disk: ReturnType<typeof useWorkspaceDisk>;
};
export function WorkspaceFileConflict(props: ConflictProps) {
  // Hidden panes can stay mounted. Retire pending decisions and any dialog
  // portal before another workspace gets focus, even if the user comes back.
  return props.disk.visible ? <ActiveConflict {...props} /> : null;
}

function ActiveConflict({ owner, path, disk }: ConflictProps) {
  const [review, setReview] = useState<Choice>();
  const [undo, setUndo] = useState<Choice>();
  const [busy, setBusy] = useState(false);
  const current = useRef(false);
  const working = useRef(false);
  const { snapshot, draft, refresh, external } = disk;
  const raw = snapshot?.file.text;
  const blocked = snapshot?.blocked;
  const latest = () => useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path));
  useLayoutEffect(() => {
    current.current = true;
    return () => {
      current.current = false;
    };
  }, []);
  useEffect(() => {
    if (!external) setReview(undefined);
  }, [external]);
  useEffect(() => {
    if (!undo) return;
    if (draft || blocked || raw !== undo.raw) {
      setUndo(undefined);
      return;
    }
    const timer = setTimeout(() => setUndo(undefined), 8000);
    return () => clearTimeout(timer);
  }, [undo, draft, blocked, raw]);
  if (!snapshot || raw == null) return null;
  if (!external) {
    if (!undo || draft || raw !== undo.raw) return null;
    return (
      <WorkspaceReloadedNotice
        onUndo={() => {
          if (!latest() && current.current)
            editFile(owner, path, raw, undo.draft.text, undo.draft.serialized);
          setUndo(undefined);
        }}
      />
    );
  }
  const act = async (action: WorkspaceDiskAction) => {
    if (working.current || draft?.saving) return;
    working.current = true;
    setBusy(true);
    try {
      if (action === "copy") {
        await navigator.clipboard.writeText(draft?.text ?? raw);
        notify({ message: "Copied the editor text." });
        return;
      }
      if (action === "retry") {
        await refresh();
        return;
      }
      if (!draft || latest() !== draft) return;
      if (
        action === "reload" &&
        !(await confirmAction(
          "Replace your unsaved edits with the latest disk version?",
          "Reload from disk?",
        ))
      )
        return;
      if (
        action === "overwrite" &&
        (!review ||
          !(await confirmAction(
            "Replace the disk version with the edits you just reviewed?",
            "Overwrite disk?",
          )))
      )
        return;
      if (!current.current || latest() !== draft) return;
      // Compare opens with a fresh read. Each decision gets another one, and
      // a write also checks the exact raw bytes in the native save operation.
      const version = await refresh();
      if (!current.current || !version || latest() !== draft) return;
      if (action === "compare") {
        setReview({ draft, raw: version.text });
        return;
      }
      if (
        version.text !== raw ||
        (review && (review.raw !== version.text || review.draft !== draft))
      ) {
        notify({ message: "This file changed again. Compare the latest version." });
        return;
      }
      if (action === "overwrite") {
        await saveFile(owner, path, { draft, disk: version.text });
        if (current.current) setReview(undefined);
      } else if (resolveDraft(draft, version.text, action === "keep")) {
        setReview(undefined);
        if (action === "reload") setUndo({ draft, raw: version.text });
        else if (latest())
          notify({ message: "Kept your edits. Save to replace the version on disk." });
      }
    } catch {
      notify({ message: "Couldn’t finish this action. Your edits are preserved.", tone: "error" });
    } finally {
      working.current = false;
      if (current.current) setBusy(false);
    }
  };
  return (
    <WorkspaceExternalChange
      blocked={blocked}
      busy={busy || !!draft?.saving}
      dirty={!!draft}
      onClose={() => setReview(undefined)}
      onAction={(action) => void act(action)}
      review={
        review
          ? {
              path,
              before: normalizedText(review.raw),
              after: review.draft.text,
              stale: review.raw !== raw || review.draft !== draft,
            }
          : undefined
      }
    />
  );
}
