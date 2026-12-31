import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { isOfflineError } from "@/features/remote-projects";
import { mergeTextThreeWay } from "@misty/work/project/threeWayMerge";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { diskChanged, registerOpenFile, reviewOpenFile } from "./agentReviews";
import { createEditorWatcherReloadCoalescer } from "./editorWatcherReloadCoalescer";
import { movingPath } from "./editorPathMove";
import {
  readWorkspaceFile,
  readWorkspaceVersion,
  watchWorkspaceFile,
  workspaceAbsolutePath,
  type WorkspaceFile,
} from "./workspaceFilesHelpers";
import {
  applyAutoMerge,
  documentKey,
  markDiskState,
  normalizedText,
  onFileSaved,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspaceDrafts";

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
  const absolute = workspaceAbsolutePath(owner, path);
  const getDraft = useCallback(() => useWorkspaceDrafts.getState().drafts.get(key), [key]);
  const draft = useWorkspaceDrafts((state) => state.drafts.get(key));
  const retry = () => setReload((n) => n + 1);
  const lastDiskText = useRef<string | null>(null);
  const missing = useRef(false);
  const apply = useCallback(
    (file: WorkspaceFile | null, url?: string, mime?: string) => {
      const existing = getDraft();
      if (editable(file)) {
        hostRevisions.current = !!file.revision;
        const prevDisk = lastDiskText.current;
        lastDiskText.current = file.text;
        missing.current = false;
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
              applyAutoMerge(owner, path, file.text, merged.merged);
              diskChanged(absolute, existing.text, normalizedText(merged.merged));
              notify({ message: "Combined your edits with changes on disk." });
              setSnapshot({ file });
              return file;
            }
          }
          markDiskState(owner, path, file.text);
        } else {
          if (!existing && prevDisk !== null && prevDisk !== file.text) {
            diskChanged(absolute, normalizedText(prevDisk), normalizedText(file.text));
          }
          markDiskState(owner, path, file.text);
        }
        setSnapshot({ file });
        return file;
      }
      missing.current = true;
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
    [absolute, getDraft, owner, path],
  );

  const reread = useCallback(
    async (hidden: boolean) => {
      const session = active.current;
      if (
        (!session && !hidden) ||
        !live.current ||
        getDraft()?.saving ||
        movingPath(workspaceAbsolutePath(owner, path))
      )
        return;
      const token = ++sequence.current;
      const file = await readWorkspaceVersion(owner, path).catch((error) =>
        isOfflineError(error) ? undefined : null,
      );
      // What the file is now can't be known while its computer is away, so nothing about it changed.
      if (file === undefined) return;
      if (
        (active.current !== session && !hidden) ||
        !live.current ||
        sequence.current !== token ||
        getDraft()?.saving ||
        movingPath(workspaceAbsolutePath(owner, path))
      )
        return;
      return apply(file);
    },
    [owner, path, getDraft, apply],
  );
  const refresh = useCallback(() => reread(false), [reread]);

  // An agent's edits are taken in even while the person looks at something else.
  useEffect(
    () =>
      registerOpenFile(absolute, {
        refresh: () => reread(true),
        text: () => {
          if (missing.current || lastDiskText.current === null) return undefined;
          return getDraft()?.text ?? normalizedText(lastDiskText.current);
        },
      }),
    [absolute, getDraft, reread],
  );
  useEffect(() => reviewOpenFile(absolute), [absolute, draft, snapshot]);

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
