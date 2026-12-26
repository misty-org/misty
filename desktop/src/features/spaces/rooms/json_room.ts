import { FILE_META, openRoomClient, type BridgeRoom } from "@misty/runtime";
import type * as Y from "yjs";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import { roomTransport } from "@/features/spaces/rooms/room_transport";

export interface JsonRoomState {
  editable: boolean;
  loaded: boolean;
  connected: boolean;
  unsaved: boolean;
}

export interface JsonRoom {
  room: BridgeRoom;
  ready: Promise<void>;
  state(): JsonRoomState;
  onState(listener: (state: JsonRoomState) => void): () => void;
  close(): void;
}

const SAVE_QUIET_MS = 2500;
const decoder = new TextDecoder();

export async function openJsonRoom(
  spaceId: string,
  fileId: string,
  _appId: string,
  codec: { load(doc: Y.Doc, text: string): void; save(doc: Y.Doc): string },
  options: { signal?: AbortSignal; notice(message: string): void },
): Promise<JsonRoom> {
  const transport = await roomTransport();
  const client = openRoomClient({
    transport,
    space: spaceId,
    key: `file:${fileId}`,
    options: { file: fileId, gc: true },
  });

  let closed = false;
  let saveTimer = 0;
  let edits = 0;
  let saveFailed = false;
  let state: JsonRoomState = {
    editable: true,
    loaded: false,
    connected: false,
    unsaved: false,
  };
  const listeners = new Set<(state: JsonRoomState) => void>();
  let resolveReady!: () => void;
  const ready = new Promise<void>((resolve) => {
    resolveReady = resolve;
  });

  const set = (next: Partial<JsonRoomState>) => {
    state = { ...state, ...next };
    for (const listener of [...listeners]) listener(state);
    if (state.loaded) resolveReady();
  };

  // Whoever may only look is told so by the server each time the room opens.
  const readRole = () => {
    const role = (client.latest ?? client.admitted)?.role;
    if (role && state.editable !== (role === "edit")) set({ editable: role === "edit" });
  };
  const stopConn = client.onConnection((connected) => {
    readRole();
    set({ connected });
  });
  const stopProblem = client.onProblem((problem) => {
    if (problem.code === "read_only") {
      if (!state.editable) return;
      set({ editable: false });
    }
    options.notice(problem.message);
  });

  const reportFailedSave = () => {
    if (closed || saveFailed) return;
    saveFailed = true;
    options.notice("Your latest changes couldn't be saved. Misty tries again when you edit.");
  };

  const scheduleSave = () => {
    if (closed || !state.loaded || !state.editable) return;
    edits += 1;
    if (!state.unsaved) set({ unsaved: true });
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => {
      if (closed || !state.editable) return;
      const saving = edits;
      try {
        const text = codec.save(client.doc);
        const blob = new Blob([text], { type: "application/json" });
        void artifactsAPI
          .saveVersion(spaceId, fileId, blob)
          .then((saved) => {
            saveFailed = false;
            announceArtifact(saved);
            if (!closed && saving === edits) set({ unsaved: false });
          })
          .catch(reportFailedSave);
      } catch {
        reportFailedSave();
      }
    }, SAVE_QUIET_MS);
  };

  const onUpdate = (_update: Uint8Array, origin: unknown) => {
    if (origin === "remote" || origin === "init-load") return;
    scheduleSave();
  };
  client.doc.on("update", onUpdate);

  void client.synced
    .then(async () => {
      if (closed || options.signal?.aborted) return;
      readRole();
      const meta = client.doc.getMap<unknown>(FILE_META);
      if (meta.get("loaded") === undefined) {
        try {
          const blob = await artifactsAPI.content(spaceId, fileId);
          const bytes = new Uint8Array(await blob.arrayBuffer());
          if (!closed && meta.get("loaded") === undefined) {
            client.doc.transact(() => {
              codec.load(client.doc, decoder.decode(bytes));
              meta.set("loaded", 1);
            }, "init-load");
          }
        } catch (cause) {
          options.notice(
            `This file couldn't be opened live. ${cause instanceof Error ? cause.message : ""}`.trim(),
          );
        }
      }
      if (!closed) set({ loaded: true, connected: true });
    })
    .catch((cause: unknown) => {
      if (!closed)
        options.notice(cause instanceof Error ? cause.message : "The room couldn't connect.");
    });

  const room: BridgeRoom = {
    doc: client.doc,
    awareness: client.awareness,
    synced: client.synced,
    lost: () => client.lost,
    onLost: (listener) => client.onLost(listener),
    onConnection: (listener) => client.onConnection(listener),
    close: () => client.close(),
  };

  return {
    room,
    ready,
    state: () => state,
    onState(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    close() {
      if (closed) return;
      closed = true;
      window.clearTimeout(saveTimer);
      client.doc.off("update", onUpdate);
      stopConn();
      stopProblem();
      listeners.clear();
      client.close();
    },
  };
}
