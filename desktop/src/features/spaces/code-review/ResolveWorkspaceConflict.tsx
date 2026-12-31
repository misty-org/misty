import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  GitConflictDialog,
  notify,
  type GitConflictChange,
  type GitConflictFile,
} from "@misty-ui/desktop";
import { checkoutChanged } from "@/shared/lib/checkoutUpdates";
import { repositoryConflictAPI, hasPendingChatEditsIn } from "@/features/agents/projectRepository";
import {
  setWorkspaceFileDirty,
  hasOtherWorkspaceFileChanges,
  useWorkspaceViewId,
} from "@/features/app-windows";

type Props = {
  account: string;
  checkout: string;
  path: string;
  spaceId?: string;
  hasPendingEdits?(): boolean;
  onClose(): void;
};

const LINK = "That workspace is no longer linked to this window.";

export function ResolveWorkspaceConflict(props: Props) {
  const key = JSON.stringify([props.account, props.spaceId, props.checkout, props.path]);
  return <ScopedResolution key={key} {...props} />;
}

function ScopedResolution({ account, checkout, path, spaceId, hasPendingEdits, onClose }: Props) {
  const view = useWorkspaceViewId();
  const target = useMemo(() => ({ account, folder: checkout, path }), [account, checkout, path]);
  const [document] = useState(() => "git-conflict:" + crypto.randomUUID());
  const [file, setFile] = useState<GitConflictFile>();
  const [error, setError] = useState<string>();
  const [link, setLink] = useState(false);
  const [busy, setBusy] = useState(true);
  const active = useRef<symbol | null>(null);
  const dirty = useCallback(
    (value: boolean) => setWorkspaceFileDirty(document, view ?? document, value),
    [document, view],
  );

  useLayoutEffect(
    () => () => {
      active.current = null;
      dirty(false);
    },
    [dirty],
  );

  const inspect = useCallback(
    async (grant = false) => {
      const token = Symbol();
      const current = () => active.current === token;
      active.current = token;
      setBusy(true);
      setError(undefined);
      setFile(undefined);
      setLink(false);
      try {
        if (grant && (!spaceId || !(await repositoryConflictAPI.link(target, spaceId, current)))) {
          if (current()) {
            setError("The checkout was not linked.");
            setLink(true);
          }
          return;
        }
        if (!current()) return;
        const snapshot = await repositoryConflictAPI.inspect(target);
        if (current()) setFile(snapshot);
      } catch (cause) {
        if (!current()) return;
        const reason = cause instanceof Error ? cause.message : String(cause);
        const unlinked = !!spaceId && reason === LINK;
        setLink(unlinked);
        setError(
          unlinked
            ? "Linking this checkout lets your local agents read and change its files. Confirm the exact folder in the system dialog to continue."
            : reason.startsWith("Only regular") || reason.startsWith("This conflict changed")
              ? reason
              : "This conflict cannot be opened for editing. Check the linked checkout and refresh changes.",
        );
      } finally {
        if (current()) {
          active.current = null;
          setBusy(false);
        }
      }
    },
    [target, spaceId],
  );
  useEffect(() => {
    void inspect();
  }, [inspect]);

  async function change(resolution: GitConflictChange) {
    if (active.current || !file || busy) return;
    if (
      hasPendingEdits?.() ||
      hasOtherWorkspaceFileChanges(document) ||
      hasPendingChatEditsIn(checkout)
    ) {
      setError("Save or discard other open editor changes before resolving this file.");
      return;
    }
    const token = Symbol();
    active.current = token;
    setBusy(true);
    setError(undefined);
    try {
      const saved = await repositoryConflictAPI.change(target, file.revision, resolution);
      if (active.current !== token) return;
      if (resolution.action === "save") {
        if (!saved || saved.text !== resolution.content) throw new Error("File changed");
        dirty(false);
        setFile(saved);
        notify({ message: "Saved the file. Review and stage it when ready." });
      } else {
        notify({ message: "Staged the conflict resolution." });
        onClose();
      }
      checkoutChanged(checkout);
    } catch (cause) {
      if (active.current !== token) return;
      const message = cause instanceof Error ? cause.message : String(cause);
      setError(
        /^(This conflict changed|This file changed|Save or discard|Resolve and save|This path uses|Only regular)/.test(
          message,
        )
          ? message
          : "The resolution could not be verified. Copy any edits, then reload the file and review the latest changes.",
      );
    } finally {
      if (active.current === token) {
        active.current = null;
        setBusy(false);
      }
    }
  }

  return (
    <GitConflictDialog
      key={file?.revision ?? "loading"}
      path={path}
      file={file}
      pending={busy}
      error={error}
      onChange={(action) => void change(action)}
      onClose={onClose}
      onDirty={dirty}
      onRetry={() => void inspect()}
      onLink={link ? () => void inspect(true) : undefined}
    />
  );
}
