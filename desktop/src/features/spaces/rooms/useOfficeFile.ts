import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { notify } from "@misty-ui/desktop";
import { isPdf } from "@misty/core/files/fileKinds";
import {
  errorTextOf,
  isOfflineLikeError,
  registerSyncFlusher,
  syncStatusActions,
} from "@features/account/sync";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import {
  fetchArtifactBytesCached,
  getPendingArtifact,
  isPendingArtifactId,
  peekArtifactBytes,
} from "@features/spaces/artifacts/artifactHandoff";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { followAgentVersions } from "./agentVersions";
import { useOfficeLiveRoom, type OfficeLiveOp } from "./officeLiveRoom";

const SAVE_AFTER_MS = 1400;
/** An editor hears of a key or a click a moment after it happened. */
const JUST_NOW_MS = 1000;
const LOOK_AGAIN_MS = 500;

/** What the Docs, Sheets and Slides editors ask of the app around them. */
export interface OfficeHost {
  document: { bytes: Uint8Array; name: string };
  save(file: { bytes: Uint8Array; name: string; mimeType: string; format: string }): Promise<void>;
  changed(): void;
  bindSave(save: () => void): void;
  bindRemoteBytes(apply: (bytes: Uint8Array) => void | Promise<void>): void;
}

type Loaded =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; bytes: Uint8Array };

function initialBytesFor(spaceId: string, id: string): Uint8Array | null {
  if (isPendingArtifactId(id)) {
    const pending = getPendingArtifact(id);
    if (pending?.initialBytes !== undefined) return pending.initialBytes;
    if (pending?.resolved) {
      const hit = peekArtifactBytes(pending.resolved.space_id, pending.resolved.id);
      if (hit) return hit;
    }
    return null;
  }
  return peekArtifactBytes(spaceId, id);
}

function useArtifactBytes(artifact: Artifact, round: number, couldNotOpen: string): Loaded {
  const { space_id: spaceId, id } = artifact;
  const startedPending = useRef(isPendingArtifactId(id));
  const [loaded, setLoaded] = useState<Loaded>(() => {
    const bytes = initialBytesFor(spaceId, id);
    return bytes !== null ? { state: "ready", bytes } : { state: "loading" };
  });

  useEffect(() => {
    // Once a brand-new pending file is already open in the editor, resolving its real server ID
    // updates `latest.current` for future saves without re-downloading or remounting the editor.
    if (round === 0 && startedPending.current && !isPendingArtifactId(id)) return;

    if (round === 0) {
      const immediate = initialBytesFor(spaceId, id);
      if (immediate !== null) {
        setLoaded({ state: "ready", bytes: immediate });
        return;
      }
    }

    let current = true;
    setLoaded({ state: "loading" });
    const read = async () => {
      if (isPendingArtifactId(id)) {
        const pending = getPendingArtifact(id);
        if (pending?.initialBytes !== undefined) return pending.initialBytes;
        const resolved = await pending?.promise;
        if (!resolved) return new Uint8Array();
        return fetchArtifactBytesCached(resolved.space_id, resolved.id, () =>
          artifactsAPI.bytes(resolved.space_id, resolved.id),
        );
      }
      if (round > 0) return artifactsAPI.bytes(spaceId, id);
      return fetchArtifactBytesCached(spaceId, id, () => artifactsAPI.bytes(spaceId, id));
    };
    read().then(
      (bytes) => {
        if (current) setLoaded({ state: "ready", bytes });
      },
      (cause: unknown) => {
        if (current) {
          setLoaded({
            state: "failed",
            error: cause instanceof Error && cause.message ? cause.message : couldNotOpen,
          });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, id, round, couldNotOpen]);

  return loaded;
}

/** An open Docs, Sheets or Slides file: its bytes, its saves, and what other people and agents change meanwhile. */
export function useOfficeFile(
  artifact: Artifact,
  kind: OfficeLiveOp["kind"],
  couldNotOpen: string,
) {
  const { space_id: spaceId, id } = artifact;
  const [round, setRound] = useState(0);
  const [liveRev, setLiveRev] = useState(0);
  const [liveBytes, setLiveBytes] = useState<Uint8Array | null>(null);
  const loaded = useArtifactBytes(artifact, round, couldNotOpen);
  const latest = useRef(artifact);
  latest.current = artifact;
  const root = useRef<HTMLDivElement>(null);
  const remoteBytesRef = useRef<((bytes: Uint8Array) => void | Promise<void>) | null>(null);
  const saveRef = useRef<(() => void) | null>(null);
  const timer = useRef(0);
  /** Saves on their way, whether the last one failed, and the last one that went through. */
  const saves = useRef({ running: 0, failed: false, version: 0 });
  /** What the editor shows is at least this version. */
  const shown = useRef(0);
  /** An agent's version, for as long as the person has something here that isn't saved. */
  const held = useRef<{ bytes: Uint8Array; version: number; retried: boolean } | null>(null);
  const touchedAt = useRef(0);

  const show = useCallback((bytes: Uint8Array, version = 0) => {
    shown.current = Math.max(shown.current, version);
    // A PDF is never put in an open editor. Its viewer takes the editor's place.
    if (isPdf(bytes)) remoteBytesRef.current = null;
    if (remoteBytesRef.current) {
      void remoteBytesRef.current(bytes);
      return;
    }
    setLiveBytes(bytes);
    setLiveRev((value) => value + 1);
  }, []);

  const { peers, broadcastBytes } = useOfficeLiveRoom(spaceId, id, kind, (bytes, version = 0) => {
    if (version && version < shown.current) return;
    if (held.current && held.current.version < version) held.current = null;
    show(bytes, version);
  });

  const saveSoon = useCallback(() => {
    syncStatusActions.markSyncing(`doc:${latest.current.id}`, {
      kind: "document",
      title: latest.current.name,
      pendingCount: 1,
    });
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      timer.current = 0;
      saveRef.current?.();
    }, SAVE_AFTER_MS);
  }, []);

  useEffect(() => {
    const syncId = `doc:${id}`;
    const saving = saves.current;
    const stopFlusher = registerSyncFlusher(
      `office-file:${id}`,
      async () => {
        if (timer.current) {
          window.clearTimeout(timer.current);
          timer.current = 0;
          saveRef.current?.();
        }
      },
      syncId,
    );
    return () => {
      stopFlusher();
      if (timer.current) {
        window.clearTimeout(timer.current);
        saveRef.current?.();
      } else if (!saving.failed && saving.running === 0) {
        syncStatusActions.removeItem(syncId);
      }
    };
  }, [id]);

  // Both kept: the person's is the newest version, and the agent's is one of the versions in the file's details.
  const tellBothKept = useCallback(() => {
    notify({
      message: `An agent changed ${latest.current.name} too. Your changes are saved as the newest version, and the agent's version is in the file's history.`,
    });
  }, []);

  useEffect(() => {
    if (isPendingArtifactId(id)) return;
    const unsaved = () => {
      const { running, failed } = saves.current;
      if (timer.current || running || failed) return true;
      if (Date.now() - touchedAt.current < JUST_NOW_MS) return true;
      // A cell is only told about once it is finished.
      const field = document.activeElement;
      return (
        (field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement) &&
        field.value !== "" &&
        Boolean(root.current?.contains(field))
      );
    };
    const lookAgain = window.setInterval(() => {
      if (!held.current) return;
      if (saves.current.failed && !held.current.retried) {
        held.current.retried = true;
        saveSoon();
      }
      if (unsaved()) return;
      const { bytes, version } = held.current;
      held.current = null;
      show(bytes, version);
    }, LOOK_AGAIN_MS);
    const agents = followAgentVersions({
      spaceId,
      fileId: id,
      from: latest.current.current_version,
      take: (bytes, version) => {
        if (version < saves.current.version) tellBothKept();
        if (version <= shown.current) return;
        if (unsaved()) held.current = { bytes, version, retried: false };
        else show(bytes, version);
      },
      failed: () =>
        notify({
          message: `What an agent just changed in ${latest.current.name} couldn't be loaded. Open it again to see it.`,
          tone: "error",
        }),
    });
    return () => {
      window.clearInterval(lookAgain);
      agents.stop();
    };
  }, [spaceId, id, saveSoon, show, tellBothKept]);

  const host = useMemo<OfficeHost | null>(() => {
    if (loaded.state !== "ready") return null;
    return {
      document: { bytes: liveBytes ?? loaded.bytes, name: latest.current.name },
      bindSave: (save) => {
        saveRef.current = save;
      },
      bindRemoteBytes: (apply) => {
        remoteBytesRef.current = apply;
      },
      changed: saveSoon,
      save: async ({ bytes, mimeType }) => {
        const now = saves.current;
        now.running += 1;
        try {
          let target = latest.current;
          if (isPendingArtifactId(target.id)) {
            const resolved = await getPendingArtifact(target.id)?.promise;
            if (!resolved) return;
            target = resolved;
          }
          const copy = new Uint8Array(bytes.byteLength);
          copy.set(bytes);
          const saved = await artifactsAPI.saveVersion(
            target.space_id,
            target.id,
            new Blob([copy], { type: mimeType }),
          );
          now.failed = false;
          now.version = saved.current_version;
          shown.current = Math.max(shown.current, now.version);
          if (held.current && held.current.version < now.version) {
            held.current = null;
            tellBothKept();
          }
          announceArtifact(saved);
          syncStatusActions.markSynced(`doc:${latest.current.id}`, {
            kind: "document",
            title: latest.current.name,
          });
          void broadcastBytes(copy, saved.current_version);
        } catch (cause) {
          now.failed = true;
          const syncId = `doc:${latest.current.id}`;
          if (isOfflineLikeError(cause)) {
            syncStatusActions.markOfflineWaiting(syncId, {
              kind: "document",
              title: latest.current.name,
              pendingCount: 1,
            });
          } else {
            syncStatusActions.markSyncError(
              syncId,
              errorTextOf(cause, "Changes couldn't be saved."),
              {
                kind: "document",
                title: latest.current.name,
                pendingCount: 1,
              },
            );
          }
          // An agent that saved at the same moment stood in the way. It is tried again.
          if (!held.current || held.current.retried)
            notify({ message: "Changes couldn't be saved.", tone: "error" });
        } finally {
          now.running -= 1;
        }
      },
    };
  }, [loaded, liveBytes, broadcastBytes, saveSoon, tellBothKept]);

  const touched = useCallback(() => {
    touchedAt.current = Date.now();
  }, []);

  const dragged = useCallback(
    (event: PointerEvent) => {
      if (event.buttons) touched();
    },
    [touched],
  );

  return {
    host,
    error: loaded.state === "failed" ? loaded.error : null,
    retry: () => setRound((value) => value + 1),
    peers,
    /** A key for the editor, which reads its document only as it starts. */
    editorKey: `${round}:${liveRev}`,
    /** Goes on the element around the editor. */
    frame: {
      ref: root,
      onKeyDownCapture: touched,
      onInputCapture: touched,
      onPointerUpCapture: touched,
      // A drag that is still going on.
      onPointerMoveCapture: dragged,
    },
  };
}
