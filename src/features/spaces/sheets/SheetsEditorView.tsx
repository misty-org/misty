import { useEffect, useMemo, useRef, useState } from "react";
import { FramedPage, PaneLoading, ToolSuspense, lazyTool, notify } from "@misty/ui";
import type { SheetsHost } from "@misty/ui/sheets";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import {
  fetchArtifactBytesCached,
  getPendingArtifact,
  isPendingArtifactId,
  peekArtifactBytes,
} from "@/features/spaces/artifacts/artifact_handoff";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { useOfficeLiveRoom } from "@/features/spaces/rooms/office_live_room";

const SAVE_AFTER_MS = 1400;

const loadSheetsEditor = async () => ({
  default: (await import("@misty/ui/sheets")).SheetsEditor,
});
const LazySheetsEditor = lazyTool(loadSheetsEditor);

type Loaded =
  { state: "loading" } | { state: "failed"; error: string } | { state: "ready"; bytes: Uint8Array };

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

function useArtifactBytes(artifact: Artifact, round: number): Loaded {
  const { space_id: spaceId, id } = artifact;
  const startedPending = useRef(isPendingArtifactId(id));
  const [loaded, setLoaded] = useState<Loaded>(() => {
    const bytes = initialBytesFor(spaceId, id);
    return bytes !== null ? { state: "ready", bytes } : { state: "loading" };
  });

  useEffect(() => {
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
            error:
              cause instanceof Error && cause.message
                ? cause.message
                : "The spreadsheet couldn't open.",
          });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, id, round]);

  return loaded;
}

export function SheetsEditorView({ artifact }: { artifact: Artifact }) {
  const [round, setRound] = useState(0);
  const [liveRev, setLiveRev] = useState(0);
  const [liveBytes, setLiveBytes] = useState<Uint8Array | null>(null);
  const remoteBytesRef = useRef<((bytes: Uint8Array) => void | Promise<void>) | null>(null);
  const remoteOpRef = useRef<((wire: string, rev: number) => void | Promise<void>) | null>(null);
  const { peers, broadcastBytes, broadcastOp } = useOfficeLiveRoom(
    artifact.space_id,
    artifact.id,
    "sheets",
    (bytes) => {
      if (remoteBytesRef.current) {
        void remoteBytesRef.current(bytes);
        return;
      }
      setLiveBytes(bytes);
      setLiveRev((value) => value + 1);
    },
    (wire, seq) => {
      void remoteOpRef.current?.(wire, seq);
    },
  );
  useEffect(() => {
    void loadSheetsEditor().catch(() => undefined);
  }, []);
  const loaded = useArtifactBytes(artifact, round);
  const latest = useRef(artifact);
  latest.current = artifact;
  const saveRef = useRef<(() => void) | null>(null);
  const timer = useRef(0);
  useEffect(
    () => () => {
      if (timer.current) {
        window.clearTimeout(timer.current);
        saveRef.current?.();
      }
    },
    [],
  );

  const host = useMemo<SheetsHost | null>(() => {
    if (loaded.state !== "ready") return null;
    return {
      document: { bytes: liveBytes ?? loaded.bytes, name: latest.current.name },
      bindSave: (save) => {
        saveRef.current = save;
      },
      bindRemoteBytes: (apply) => {
        remoteBytesRef.current = apply;
      },
      bindRemoteOp: (apply) => {
        remoteOpRef.current = apply;
      },
      emitCollabOp: (wire) => {
        void broadcastOp(wire);
      },
      changed: () => {
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => {
          timer.current = 0;
          saveRef.current?.();
        }, SAVE_AFTER_MS);
      },
      save: async ({ bytes, mimeType }) => {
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
          announceArtifact(saved);
          void broadcastBytes(copy);
        } catch {
          notify({ message: "Changes couldn't be saved.", tone: "error" });
        }
      },
    };
  }, [loaded, liveBytes, broadcastBytes, broadcastOp]);

  if (loaded.state !== "ready" || !host) {
    return (
      <FramedPage>
        <PaneLoading
          label="Opening the spreadsheet"
          what="the spreadsheet"
          error={loaded.state === "failed" ? loaded.error : null}
          onRetry={() => setRound((value) => value + 1)}
        />
      </FramedPage>
    );
  }
  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 size-full overflow-hidden">
      <OfficePresenceOverlay spaceId={artifact.space_id} artifactId={artifact.id} peers={peers} />
      <ToolSuspense label="Opening the spreadsheet" what="the spreadsheet editor">
        <LazySheetsEditor key={`${round}:${liveRev}`} host={host} />
      </ToolSuspense>
    </div>
  );
}
