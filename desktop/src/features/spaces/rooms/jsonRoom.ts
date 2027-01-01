import { FILE_META, openRoomClient, type BridgeRoom } from "@misty/live";
import type * as Y from "yjs";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import { roomTransport } from "@features/spaces/rooms/roomTransport";
import { followAgentVersions, mergeSaved } from "./agentVersions";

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

/** How a kind of file is read into a live document and written out of it. */
export interface JsonCodec {
  load(doc: Y.Doc, text: string): void;
  save(doc: Y.Doc): string;
  /** The document a file holds, for a kind that keeps it whole. Two of those merge. */
  state?: (text: string) => Uint8Array;
  /** Brings what changed between two saved files into the document, for a kind that doesn't keep it whole. */
  merge?: (doc: Y.Doc, before: string, after: string) => void;
}

const SAVE_QUIET_MS = 2500;
const AGENT_ORIGIN = "agent-version";
const decoder = new TextDecoder();

export async function openJsonRoom(
  spaceId: string,
  fileId: string,
  _appId: string,
  codec: JsonCodec,
  options: { signal?: AbortSignal; version: number; notice(message: string): void },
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
  let saveAgain = false;
  let saved = 0;
  let sending = false;
  /** What was saved while nobody had the file open is read once, as it opens. */
  let sinceLast: Promise<void> | undefined;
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
    if (closed) return;
    // Two people who draw at the same moment save at the same moment, and only one of them gets through.
    if (!saveAgain) {
      saveAgain = true;
      saveTimer = window.setTimeout(saveNow, SAVE_QUIET_MS * (1 + Math.random()));
      return;
    }
    if (saveFailed) return;
    saveFailed = true;
    options.notice("Your latest changes couldn't be saved. Misty tries again when you edit.");
  };

  const scheduleSave = () => {
    if (closed || !state.loaded || !state.editable) return;
    edits += 1;
    if (!state.unsaved) set({ unsaved: true });
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(saveNow, SAVE_QUIET_MS);
  };
  const saveNow = () => void save().catch(reportFailedSave);

  const save = async () => {
    // Saving before an agent's version is taken in would save over it.
    await sinceLast;
    await agents?.caughtUp();
    if (closed || !state.editable || !state.unsaved) return;
    const saving = edits;
    const blob = new Blob([codec.save(client.doc)], { type: "application/json" });
    sending = true;
    const made = await artifactsAPI.saveVersion(spaceId, fileId, blob).finally(() => {
      sending = false;
    });
    saved = made.current_version;
    saveFailed = false;
    saveAgain = false;
    announceArtifact(made);
    if (codec.merge) client.doc.transact(() => meta.set("version", saved), AGENT_ORIGIN);
    if (!closed && saving === edits) set({ unsaved: false });
  };

  const { state: stateOf, merge: mergeChange } = codec;
  const meta = client.doc.getMap<unknown>(FILE_META);
  const textAt = async (version: number) =>
    decoder.decode(await artifactsAPI.bytes(spaceId, fileId, version));
  /** Takes in what an agent changed from one saved version to another. */
  const takeChange = async (from: number, to: number) => {
    const [before, after] = await Promise.all([textAt(from), textAt(to)]);
    if (closed) return;
    client.doc.transact(
      () => {
        mergeChange?.(client.doc, before, after);
        meta.set("version", Math.max(to, Number(meta.get("version") ?? 0)));
      },
      state.editable ? AGENT_ORIGIN : client.origin,
    );
  };
  // Whoever may only look keeps it to themselves: the room takes nothing from them.
  const merge = (saved: Uint8Array) =>
    mergeSaved(client.doc, saved, state.editable ? AGENT_ORIGIN : client.origin);

  const agents = stateOf || mergeChange
    ? followAgentVersions({
        spaceId,
        fileId,
        from: options.version,
        each: !stateOf,
        take: async (bytes, version) => {
          await ready;
          if (closed) return;
          if (!stateOf) {
            await takeChange(version - 1, version);
            if (sending || version < saved) scheduleSave();
            return;
          }
          const more = merge(stateOf(decoder.decode(bytes)));
          // A save that is newer, or on its way, went out without the agent's words.
          if (more || sending || version < saved) return scheduleSave();
          // The file has all of it already, saved by the agent.
          window.clearTimeout(saveTimer);
          if (state.unsaved) set({ unsaved: false });
        },
        failed: () => options.notice("What an agent just changed here couldn't be loaded."),
      })
    : null;

  const onUpdate = (_update: Uint8Array, origin: unknown) => {
    if (origin === client.origin || origin === "init-load" || origin === AGENT_ORIGIN) return;
    scheduleSave();
  };
  client.doc.on("update", onUpdate);

  void client.synced
    .then(async () => {
      if (closed || options.signal?.aborted) return;
      readRole();
      const has = Number(meta.get("version") ?? options.version);
      if (meta.get("loaded") !== undefined && mergeChange && has < options.version)
        sinceLast = takeChange(has, options.version).catch(() => undefined);
      if (meta.get("loaded") !== undefined && stateOf)
        sinceLast = artifactsAPI
          .bytes(spaceId, fileId)
          .then((bytes) => {
            if (!closed) merge(stateOf(decoder.decode(bytes)));
          })
          .catch(() => undefined);
      if (meta.get("loaded") === undefined) {
        try {
          const blob = await artifactsAPI.content(spaceId, fileId);
          const bytes = new Uint8Array(await blob.arrayBuffer());
          if (!closed && meta.get("loaded") === undefined) {
            client.doc.transact(() => {
              codec.load(client.doc, decoder.decode(bytes));
              meta.set("loaded", 1);
              if (mergeChange) meta.set("version", options.version);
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
      agents?.stop();
      client.doc.off("update", onUpdate);
      stopConn();
      stopProblem();
      listeners.clear();
      client.close();
    },
  };
}
