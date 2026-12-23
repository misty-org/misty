import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { mergeTextThreeWay, recordAgentEdit } from "@/features/editor";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { createEditorWatcherReloadCoalescer } from "./editor_watcher_reload_coalescer";
import { movingPath } from "./editor_path_move";
import {
  readWorkspaceFile,
  readWorkspaceVersion,
  watchWorkspaceFile,
  workspaceAbsolutePath,
  type WorkspaceFile,
} from "./workspace_files";
import {
  applyAutoMerge,
  documentKey,
  markDiskState,
  normalizedText,
  onFileSaved,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";

type Snapshot = {
  file: WorkspaceFile;
  url?: string;
  mime?: string;
  blocked?: "unavailable" | "nontext";
};

function editable(
  file: WorkspaceFile | undefined | null,
): file is WorkspaceFile & { text: string } {
  return file?.kind === "text" && !file.truncated && file.text !== null;
}

// Do not subscribe to a private editor, a hidden tab, a byte preview, or any
// folder beyond the one approved for this mounted Workbench document.
function useVisibleFile() {
  const focused = useWorkspaceViewFocused();
  const [visible, setVisible] = useState(() => document.visibilityState !== "hidden");
  useEffect(() => {
    const check = () => setVisible(document.visibilityState !== "hidden");
    document.addEventListener("visibilitychange", check);
    return () => document.removeEventListener("visibilitychange", check);
  }, []);
  return focused && visible;
}

export function useWorkspaceDisk(owner: EditorOwner, path: string, onRead: (path: string) => void) {
  const [snapshot, setSnapshot] = useState<Snapshot | null>();
  const [reload, setReload] = useState(0);
  const live = useRef(false);
  const sequence = useRef(0);
  const hostRevisions = useRef(false);
  const visible = useVisibleFile();
  const active = useRef<object | null>(null);
  useLayoutEffect(() => {
    if (!visible) return;
    active.current = {};
    return () => {
      active.current = null;
    };
  }, [visible]);
  // A caller may pass a new function on every render, which must never read the file again: that
  // would take down the editor in the middle of a word.
  const reportRead = useRef(onRead);
  useLayoutEffect(() => {
    reportRead.current = onRead;
  });
  const key = documentKey(owner, path);
  const getDraft = useCallback(() => useWorkspaceDrafts.getState().drafts.get(key), [key]);
  const draft = useWorkspaceDrafts((state) => state.drafts.get(key));
  const retry = () => setReload((n) => n + 1);
  const lastDiskText = useRef<string | null>(null);
  const apply = useCallback(
    (file: WorkspaceFile | null, url?: string, mime?: string) => {
      const existing = getDraft();
      if (editable(file)) {
        hostRevisions.current = !!file.revision;
        const prevDisk = lastDiskText.current;
        if (existing && !existing.saving && file.text !== existing.original) {
          // Plain-text drafts attempt a 3-way merge automatically; overlapping edits fall back
          // to the existing conflict view (`markDiskState` sets `external = true`).
          if (existing.serialized === undefined) {
            const merged = mergeTextThreeWay(
              normalizedText(existing.original),
              existing.text,
              normalizedText(file.text),
            );
            if (merged.kind === "clean") {
              recordAgentEdit(key, path, normalizedText(existing.original), normalizedText(file.text));
              applyAutoMerge(owner, path, file.text, merged.merged);
              notify({ message: "Combined your edits with changes on disk." });
              lastDiskText.current = file.text;
              setSnapshot({ file });
              return file;
            }
          }
          markDiskState(owner, path, file.text);
        } else {
          if (!existing && prevDisk !== null && prevDisk !== file.text) {
            recordAgentEdit(key, path, normalizedText(prevDisk), normalizedText(file.text));
          }
          markDiskState(owner, path, file.text);
        }
        lastDiskText.current = file.text;
        setSnapshot({ file });
        return file;
      }
      // A missing or replaced file cannot erase the last editable version.
      markDiskState(owner, path, null);
      setSnapshot((previous) => {
        const retained = editable(previous?.file)
          ? previous.file
          : existing
            ? {
                kind: "text" as const,
                text: existing.original,
                size: existing.original.length,
                mtimeMs: 0,
                truncated: false,
              }
            : undefined;
        if (retained) return { file: retained, blocked: file ? "nontext" : "unavailable" };
        return file ? { file, url, mime } : null;
      });
      return null;
    },
    [getDraft, key, owner, path],
  );

  const refresh = useCallback(async () => {
    const session = active.current;
    if (
      !session ||
      !live.current ||
      getDraft()?.saving ||
      movingPath(workspaceAbsolutePath(owner, path))
    )
      return;
    const token = ++sequence.current;
    const file = await readWorkspaceVersion(owner, path).catch(() => null);
    if (
      active.current !== session ||
      !live.current ||
      sequence.current !== token ||
      getDraft()?.saving ||
      movingPath(workspaceAbsolutePath(owner, path))
    )
      return;
    return apply(file);
  }, [owner, path, getDraft, apply]);

  useLayoutEffect(() => {
    live.current = true;
    const invalidateReads = () => ++sequence.current;
    const stop = onFileSaved(owner, path, (content) => {
      invalidateReads();
      lastDiskText.current = content;
      setSnapshot((old) => ({
        file: {
          kind: "text",
          text: content,
          truncated: false,
          mtimeMs: 0,
          size: content.length,
          revision: old?.file.revision,
        },
      }));
      // Acquire the host revision after the save has cleared its write lock.
      queueMicrotask(() => {
        if (live.current && hostRevisions.current) void refresh();
      });
    });
    return () => {
      live.current = false;
      invalidateReads();
      stop();
    };
  }, [owner, path, refresh]);

  useEffect(() => {
    const token = ++sequence.current;
    let url: string | undefined;
    setSnapshot(undefined);
    void readWorkspaceFile(owner, path).then(
      ({ file, blob, mime }) => {
        if (!live.current || token !== sequence.current) return;
        if (blob) url = URL.createObjectURL(blob);
        apply(file, url, mime);
        reportRead.current(path);
      },
      () => {
        if (live.current && token === sequence.current) apply(null);
      },
    );
    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  }, [owner, path, reload, apply]);

  const enabled = visible && !snapshot?.blocked && editable(snapshot?.file);
  const revision = enabled ? snapshot?.file.revision : undefined;
  const problem = draft?.error;
  const external =
    !!snapshot?.blocked ||
    (editable(snapshot?.file) && !!draft && snapshot.file.text !== draft.original);
  useLayoutEffect(() => {
    if (editable(snapshot?.file) && draft && !draft.saving && external !== !!draft.external)
      markDiskState(owner, path, snapshot?.blocked ? null : (snapshot?.file.text ?? null));
  }, [owner, path, draft, snapshot, external]);
  useEffect(() => {
    if (problem && enabled) void refresh();
  }, [problem, enabled, refresh]);

  useEffect(() => {
    if (!enabled) return;
    const monitor = createEditorWatcherReloadCoalescer();
    let stopped = false;
    let lease: string | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const check = () =>
      monitor.run(key, async () => {
        if (!stopped) await refresh();
      });
    const wait = async () => {
      if (stopped) return;
      if (!revision || !crypto.randomUUID) {
        // Older hosts have no watch revision. Use the original scoped read.
        check();
        timer = setTimeout(wait, 6000);
        return;
      }
      const id = crypto.randomUUID();
      lease = id;
      const result = await watchWorkspaceFile(owner, path, id, revision).catch(() => undefined);
      if (stopped || id !== lease) return;
      lease = undefined;
      if (result === "changed") check();
      if (result !== "cancelled")
        timer = setTimeout(wait, result === "timeout" ? 0 : result === "changed" ? 300 : 6000);
      if (!result) check();
    };
    if (revision) queueMicrotask(() => void wait());
    else timer = setTimeout(wait, 6000);
    window.addEventListener("focus", check);
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
      if (lease) void watchWorkspaceFile(owner, path, lease, null).catch(() => {});
      monitor.dispose();
      window.removeEventListener("focus", check);
    };
  }, [enabled, key, owner, path, refresh, revision]);
  return { snapshot, retry, draft, refresh, external, visible };
}
