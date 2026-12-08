import {
  FILE_META,
  FILE_TEXT,
  FINAL_CLOSES,
  CLOSE_CODES,
  MistyError,
  type BridgeRoom,
  type FileRoomOpener,
  type FileRoomSession,
  type RoomEvent,
  type SealedRoomWireOptions,
  type TransportConnection,
} from "@misty/sdk";
import * as decoding from "lib0/decoding";
import {
  Awareness,
  applyAwarenessUpdate,
  encodeAwarenessUpdate,
  removeAwarenessStates,
} from "y-protocols/awareness";
import * as Y from "yjs";
import { invoke } from "@/native/invoke";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { artifactFileRef, artifactHostError } from "./artifact_app_files";
import { roomTransport } from "./room_transport";

const REMOTE = Symbol("misty-sealed-room");
const SNAPSHOT_EVERY = 50;
const SEND_AFTER_MS = 40;
const AWARENESS_AFTER_MS = 100;
const SAVE_QUIET_MS = 30_000;
const SERIALIZE_BOUND_MS = 60_000;
const RECONNECT_MS = [1_000, 3_000, 10_000, 30_000];
const MAX_ROOM_BYTES = 256;

const LIVE_TEXT_EXTENSIONS = new Set(
  (
    ".txt .text .md .markdown .mdx .rst .adoc .csv .tsv .log .ini .cfg .conf .toml .yaml .yml .json .jsonc .xml " +
    ".html .htm .css .scss .less .js .mjs .cjs .jsx .ts .tsx .py .rb .go .rs .java .kt .swift .c .h .cc .cpp .hpp " +
    ".cs .php .sh .bash .zsh .fish .sql .lua .r .tex .vue .svelte .graphql .proto"
  ).split(" "),
);

export function liveTextName(name: string): string | null {
  const dot = name.lastIndexOf(".");
  const extension = dot >= 0 ? name.slice(dot).toLowerCase() : "";
  return LIVE_TEXT_EXTENSIONS.has(extension) ? FILE_TEXT : null;
}

export function sealedRoomKey(fileId: string, appId: string, key?: string): string {
  const room = !key || key === fileId ? `sealed:${fileId}` : `sealed:${fileId}:${appId}:${key}`;
  if (new TextEncoder().encode(room).length > MAX_ROOM_BYTES || [...room].some((c) => c.charCodeAt(0) < 0x20))
    throw new MistyError("invalid", "That room key is too long.");
  return room;
}

const toBase64 = (bytes: Uint8Array) => {
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000)
    text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
};

const fromBase64 = (text: string) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

export {
  agentThreadOpen,
  agentThreadSeal,
  type AgentThreadPart,
  type AgentThreadTarget,
  type SealedAgentThreadPart,
} from "./agent_thread_sealing";

type Part = "update" | "awareness" | "snapshot";

interface Sealer {
  seal(part: Part, plain: Uint8Array, covers?: number): Promise<string>;
  open(items: { part: Part; covers?: number; sealed: string }[]): Promise<(Uint8Array | null)[]>;
  refresh(): void;
}

function sealer(projectId: string, artifactId: string, room: string): Sealer {
  let fresh = false;
  return {
    async seal(part, plain, covers) {
      const asked = fresh;
      fresh = false;
      return invoke<string>("project_room_seal", {
        projectId,
        artifactId,
        room,
        part,
        covers: covers ?? null,
        plain: toBase64(plain),
        fresh: asked,
      });
    },
    async open(items) {
      if (!items.length) return [];
      const opened = await invoke<(string | null)[]>("project_room_open", {
        projectId,
        artifactId,
        room,
        items: items.map((item) => ({ part: item.part, covers: item.covers ?? null, sealed: item.sealed })),
      });
      return opened.map((plain) => (plain === null ? null : fromBase64(plain)));
    },
    refresh() {
      fresh = true;
    },
  };
}

function awarenessClients(update: Uint8Array): number[] {
  const decoder = decoding.createDecoder(update);
  const count = decoding.readVarUint(decoder);
  const clients: number[] = [];
  for (let index = 0; index < count; index += 1) {
    clients.push(decoding.readVarUint(decoder));
    decoding.readVarUint(decoder);
    decoding.readVarString(decoder);
  }
  return clients;
}

async function loaderClient(fileId: string, version: number): Promise<number> {
  const digest = new Uint8Array(
    await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`misty load\n${fileId}\n${version}`)),
  );
  const id = ((digest[0] << 24) | (digest[1] << 16) | (digest[2] << 8) | digest[3]) >>> 0;
  return id || 1;
}

const sameBytes = (a: Uint8Array | null, b: Uint8Array) =>
  a !== null && a.length === b.length && a.every((value, index) => value === b[index]);

const closedError = (code: number) =>
  code === CLOSE_CODES.not_found || code === CLOSE_CODES.gone
    ? new MistyError("not_found", "That file isn't in the Project's artifacts any more.")
    : code === CLOSE_CODES.bad_open
      ? new MistyError("invalid", "The server refused how this file's live room was opened.")
      : new MistyError("permission_denied", "You don't have access to this file's live room.");

export interface SealedFileRoomsOptions {
  notice?(message: string): void;
}

export function sealedFileOpener(
  spaceId: string,
  appId: string,
  options: SealedFileRoomsOptions = {},
): FileRoomOpener {
  return async (fileId, asked, emit, fail) => {
    let artifact: Artifact;
    try {
      artifact = await artifactsAPI.get(spaceId, fileId);
    } catch (cause) {
      const problem = artifactHostError(cause);
      throw new MistyError(problem.code === "not_found" ? "not_found" : "internal", problem.message);
    }
    if (!artifact.project_id)
      throw new MistyError("unsupported", "Only a Project's artifacts open as live documents.");
    if (asked.signal?.aborted) throw new MistyError("cancelled", "The app left the room.");
    const project = artifact.project_id;
    const room = sealedRoomKey(fileId, appId, asked.key);
    const keys = sealer(project, fileId, room);
    const chosen = asked.text !== undefined ? asked.text : liveTextName(artifact.name);
    const format: "text" | "app" = chosen === null ? "app" : "text";
    const textName = chosen ?? FILE_TEXT;

    const doc = new Y.Doc({ gc: asked.gc });
    const confirmed = new Y.Doc({ gc: asked.gc });
    const awareness = new Awareness(doc);
    clearInterval((awareness as unknown as { _checkInterval?: ReturnType<typeof setInterval> })._checkInterval);
    const meta = doc.getMap<unknown>(FILE_META);

    let link: TransportConnection | null = null;
    let movedTo: string | undefined;
    let role: "edit" | "view" = "view";
    let connected = false;
    let everSynced = false;
    let closed = false;
    let lost: MistyError | null = null;
    let writer = false;
    let hasWriter = false;
    let started = false;
    let told = "";
    let newest = 0;
    let sinceSnapshot = 0;
    let snapshotting = false;
    let attempts = 0;
    let generation = 0;
    let loading = false;
    let dirty = false;
    let saving: Promise<void> | null = null;
    let lastSaved: Uint8Array | null = null;
    let readOnlySaid = false;
    let refusals = 0;
    let request = 0;
    let inbox: Promise<void> = Promise.resolve();
    let queued: Uint8Array[] = [];
    let inflight: Uint8Array[] = [];
    let sendTimer: ReturnType<typeof setTimeout> | undefined;
    let awarenessTimer: ReturnType<typeof setTimeout> | undefined;
    let saveTimer: ReturnType<typeof setTimeout> | undefined;
    let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
    const awarenessDue = new Set<number>();
    const remoteClients = new Map<string, Set<number>>();
    const serializing = new Map<number, { resolve(data: Uint8Array): void; reject(error: Error): void }>();
    const lostListeners = new Set<() => void>();
    const connectionListeners = new Set<(connected: boolean) => void>();
    const problemListeners = new Set<(problem: MistyError) => void>();

    let resolveSynced!: () => void;
    let rejectSynced!: (error: Error) => void;
    const synced = new Promise<void>((resolve, reject) => {
      resolveSynced = resolve;
      rejectSynced = reject;
    });
    synced.catch(() => undefined);
    let resolveOpened!: () => void;
    let rejectOpened!: (error: Error) => void;
    const opened = new Promise<void>((resolve, reject) => {
      resolveOpened = resolve;
      rejectOpened = reject;
    });
    opened.catch(() => undefined);

    const problem = (error: MistyError) => {
      for (const listener of [...problemListeners]) listener(error);
    };
    const setConnected = (next: boolean) => {
      if (connected === next) return;
      connected = next;
      for (const listener of [...connectionListeners]) listener(next);
    };
    const loaded = () => meta.get("loaded") !== undefined;
    const tell = () => {
      if (!started || closed) return;
      const state = {
        file: artifactFileRef(artifact) as unknown as Extract<RoomEvent, { type: "file" }>["file"],
        format,
        writer,
        loaded: loaded(),
        editable: role === "edit",
        has_writer: hasWriter,
      };
      const key = JSON.stringify(state);
      if (key === told) return;
      told = key;
      emit({ type: "file", ...state });
    };

    const send = (message: Record<string, unknown>) => {
      if (!link || !connected) return false;
      link.sendText(message);
      return true;
    };

    const sendUpdate = async (plain: Uint8Array) => {
      const at = generation;
      const sealed = await keys.seal("update", plain);
      if (at !== generation || closed || !connected) return;
      inflight.push(plain);
      send({ type: "sealed_update", sealed });
    };

    const flush = () => {
      sendTimer = undefined;
      if (!queued.length || !connected || !everSynced || role !== "edit") return;
      const plain = Y.mergeUpdates(queued.splice(0));
      void sendUpdate(plain).catch((cause: unknown) => problem(asProblem(cause)));
    };

    const resync = () => {
      queued = [];
      const missing = Y.encodeStateAsUpdate(doc, Y.encodeStateVector(confirmed));
      if (role !== "edit" || missing.length <= 2) return;
      void sendUpdate(missing).catch((cause: unknown) => problem(asProblem(cause)));
    };

    const maybeSnapshot = () => {
      if (!writer || snapshotting || sinceSnapshot < SNAPSHOT_EVERY || inflight.length || !connected) return;
      snapshotting = true;
      const covers = newest;
      const at = generation;
      void keys
        .seal("snapshot", Y.encodeStateAsUpdate(confirmed), covers)
        .then((sealed) => {
          if (at !== generation || !send({ type: "sealed_snapshot", covers, sealed })) snapshotting = false;
        })
        .catch(() => {
          snapshotting = false;
        });
    };

    const save = async () => {
      if (!writer || !loaded()) return;
      dirty = false;
      let bytes: Uint8Array;
      if (format === "text") {
        bytes = new TextEncoder().encode(doc.getText(textName).toString());
      } else {
        request += 1;
        const asking = request;
        bytes = await new Promise<Uint8Array>((resolve, reject) => {
          const bound = setTimeout(() => {
            serializing.delete(asking);
            reject(new MistyError("stalled", "The app took too long to save this file."));
          }, SERIALIZE_BOUND_MS);
          serializing.set(asking, {
            resolve: (data) => {
              clearTimeout(bound);
              resolve(data);
            },
            reject: (error) => {
              clearTimeout(bound);
              reject(error);
            },
          });
          emit({ type: "serialize", request: asking });
        });
      }
      if (sameBytes(lastSaved, bytes)) return;
      const saved = await artifactsAPI.saveVersion(spaceId, fileId, bytes);
      lastSaved = bytes;
      artifact = saved;
      announceArtifact(saved);
      tell();
    };

    const saveSoon = () => {
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        saveTimer = undefined;
        if (saving) return;
        saving = save()
          .catch((cause: unknown) => {
            dirty = true;
            options.notice?.(`${artifact.name} couldn't be saved as a new version. ${asProblem(cause).message}`);
          })
          .finally(() => {
            saving = null;
          });
      }, SAVE_QUIET_MS);
    };

    const maybeLoad = async () => {
      if (!everSynced || !writer || role !== "edit" || loaded() || loading || closed) return;
      loading = true;
      try {
        const version = artifact.current_version;
        const data = await (await artifactsAPI.content(spaceId, fileId)).arrayBuffer();
        if (closed || loaded() || !writer) return;
        if (format === "app") {
          request += 1;
          emit({ type: "load", request, version, data });
          return;
        }
        const bytes = new Uint8Array(data);
        const scratch = new Y.Doc({ gc: asked.gc });
        scratch.clientID = await loaderClient(fileId, version);
        scratch.transact(() => {
          scratch.getText(textName).insert(0, new TextDecoder().decode(bytes));
          scratch.getMap<unknown>(FILE_META).set("loaded", version);
        });
        if (closed || loaded()) return;
        Y.applyUpdate(doc, Y.encodeStateAsUpdate(scratch));
        scratch.destroy();
        lastSaved = bytes;
      } catch (cause) {
        problem(asProblem(cause));
      } finally {
        loading = false;
        tell();
      }
    };

    const applyRemote = (target: Y.Doc, update: Uint8Array) => {
      Y.applyUpdate(target, update, REMOTE);
    };

    const handle = async (message: Record<string, unknown>, at: number) => {
      if (at !== generation || closed) return;
      switch (message.type) {
        case "sealed_snapshot": {
          const covers = Number(message.covers) || 0;
          const [plain] = await keys.open([{ part: "snapshot", covers, sealed: String(message.sealed) }]);
          if (plain) {
            applyRemote(confirmed, plain);
            applyRemote(doc, plain);
          }
          newest = Math.max(newest, covers);
          return;
        }
        case "sealed_updates": {
          const updates = Array.isArray(message.updates) ? (message.updates as { id: number; sealed: string }[]) : [];
          const plains = await keys.open(updates.map((update) => ({ part: "update" as const, sealed: update.sealed })));
          plains.forEach((plain, index) => {
            if (plain) {
              applyRemote(confirmed, plain);
              applyRemote(doc, plain);
            }
            newest = Math.max(newest, Number(updates[index]?.id) || 0);
            sinceSnapshot += 1;
          });
          return;
        }
        case "sealed_synced": {
          newest = Math.max(newest, Number(message.newest) || 0);
          const first = !everSynced;
          everSynced = true;
          attempts = 0;
          setConnected(true);
          resync();
          if (first) resolveSynced();
          tell();
          void maybeLoad();
          maybeSnapshot();
          return;
        }
        case "sealed_update": {
          const [plain] = await keys.open([{ part: "update", sealed: String(message.sealed) }]);
          if (plain) {
            applyRemote(confirmed, plain);
            applyRemote(doc, plain);
          }
          newest = Math.max(newest, Number(message.id) || 0);
          sinceSnapshot += 1;
          maybeSnapshot();
          return;
        }
        case "sealed_ack": {
          const plain = inflight.shift();
          if (plain) Y.applyUpdate(confirmed, plain, REMOTE);
          refusals = 0;
          newest = Math.max(newest, Number(message.id) || 0);
          sinceSnapshot += 1;
          maybeSnapshot();
          return;
        }
        case "sealed_snapshot_saved":
          snapshotting = false;
          sinceSnapshot = 0;
          return;
        case "sealed_awareness": {
          const conn = String(message.conn ?? "");
          const [plain] = await keys.open([{ part: "awareness", sealed: String(message.sealed) }]);
          if (!plain) return;
          try {
            const clients = awarenessClients(plain).filter((client) => client !== awareness.clientID);
            const held = remoteClients.get(conn) ?? new Set<number>();
            for (const client of clients) held.add(client);
            remoteClients.set(conn, held);
            applyAwarenessUpdate(awareness, plain, REMOTE);
          } catch {
            return;
          }
          return;
        }
        case "sealed_left": {
          const conn = String(message.conn ?? "");
          const clients = [...(remoteClients.get(conn) ?? [])];
          remoteClients.delete(conn);
          if (clients.length) removeAwarenessStates(awareness, clients, REMOTE);
          return;
        }
        case "sealed_writer":
          writer = message.writer === true;
          hasWriter = message.has_writer === true;
          tell();
          void maybeLoad();
          if (writer && dirty) saveSoon();
          return;
        case "error": {
          const of = message.of;
          if (of === "update") inflight.shift();
          if (of === "snapshot") snapshotting = false;
          if (message.code === "epoch_refused") {
            keys.refresh();
            refusals += 1;
            if (of === "update" && refusals <= 3) resync();
            else if (of === "update")
              problem(new MistyError("permission_denied", "This computer doesn't hold the Project's current key yet."));
            return;
          }
          if (message.code === "read_only") {
            if (!readOnlySaid) {
              readOnlySaid = true;
              problem(new MistyError("read_only", "You can see this file but not change it."));
            }
            return;
          }
          if (of === "update")
            problem(new MistyError("save_failed", "A change couldn't be kept by the server. Misty sends it again when the room reconnects."));
          return;
        }
        case "moved":
          if (typeof message.url === "string" && message.url) movedTo = message.url;
          return;
        default:
          return;
      }
    };

    const lose = (error: MistyError) => {
      if (lost || closed) return;
      lost = error;
      rejectSynced(error);
      rejectOpened(error);
      setConnected(false);
      for (const listener of [...lostListeners]) listener();
      fail(error);
    };

    const connect = async () => {
      if (closed || lost) return;
      generation += 1;
      const at = generation;
      inflight = [];
      snapshotting = false;
      let transport;
      try {
        transport = await roomTransport();
      } catch (cause) {
        lose(asProblem(cause));
        return;
      }
      if (closed || at !== generation) return;
      const url = movedTo;
      movedTo = undefined;
      const wire: SealedRoomWireOptions = { file: fileId, project, sealed: true };
      link = transport.open(
        { space: spaceId, key: room, options: wire, ...(url === undefined ? {} : { url }) },
        {
          opened(said) {
            if (at !== generation || closed) return;
            role = said.role;
            resolveOpened();
          },
          binary() {},
          text(message) {
            if (at !== generation || closed) return;
            inbox = inbox.then(() => handle(message, at)).catch((cause: unknown) => problem(asProblem(cause)));
          },
          closed(code) {
            if (at !== generation || closed) return;
            link = null;
            setConnected(false);
            if (FINAL_CLOSES.has(code)) {
              lose(closedError(code));
              return;
            }
            const wait = code === CLOSE_CODES.moved ? 0 : RECONNECT_MS[Math.min(attempts, RECONNECT_MS.length - 1)];
            attempts += 1;
            reconnectTimer = setTimeout(() => void connect(), wait);
          },
        },
      );
    };

    const onDocUpdate = (update: Uint8Array, origin: unknown) => {
      if (origin === REMOTE) {
        if (writer && loaded()) {
          dirty = true;
          saveSoon();
        }
        tell();
        return;
      }
      if (role !== "edit") return;
      queued.push(update);
      if (writer && loaded()) {
        dirty = true;
        saveSoon();
      }
      tell();
      if (sendTimer === undefined) sendTimer = setTimeout(flush, SEND_AFTER_MS);
    };
    doc.on("update", onDocUpdate);

    const flushAwareness = () => {
      awarenessTimer = undefined;
      const clients = [...awarenessDue];
      awarenessDue.clear();
      if (!clients.length || !connected) return;
      const plain = encodeAwarenessUpdate(awareness, clients);
      const at = generation;
      void keys
        .seal("awareness", plain)
        .then((sealed) => {
          if (at === generation) send({ type: "sealed_awareness", sealed });
        })
        .catch(() => undefined);
    };
    const onAwareness = (
      { added, updated, removed }: { added: number[]; updated: number[]; removed: number[] },
      origin: unknown,
    ) => {
      if (origin === REMOTE) return;
      for (const client of [...added, ...updated, ...removed]) awarenessDue.add(client);
      if (awarenessTimer === undefined) awarenessTimer = setTimeout(flushAwareness, AWARENESS_AFTER_MS);
    };
    awareness.on("update", onAwareness);

    const teardown = () => {
      clearTimeout(sendTimer);
      clearTimeout(awarenessTimer);
      clearTimeout(saveTimer);
      clearTimeout(reconnectTimer);
      generation += 1;
      for (const pending of serializing.values())
        pending.reject(new MistyError("cancelled", "The app left the room."));
      serializing.clear();
      doc.off("update", onDocUpdate);
      awareness.off("update", onAwareness);
      link?.close();
      link = null;
      awareness.destroy();
      doc.destroy();
      confirmed.destroy();
    };

    const close = () => {
      if (closed) return;
      flush();
      const finishing = writer && dirty && loaded() ? (saving ?? save()) : saving;
      closed = true;
      rejectSynced(new MistyError("cancelled", "The app left the room."));
      if (!finishing) {
        teardown();
        return;
      }
      void finishing
        .catch((cause: unknown) =>
          options.notice?.(`${artifact.name} couldn't be saved as a new version. ${asProblem(cause).message}`),
        )
        .finally(teardown);
    };

    const onAbort = () => close();
    asked.signal?.addEventListener("abort", onAbort, { once: true });
    void connect();
    try {
      await opened;
    } catch (cause) {
      close();
      throw asProblem(cause);
    } finally {
      asked.signal?.removeEventListener("abort", onAbort);
    }
    if (asked.signal?.aborted) {
      close();
      throw new MistyError("cancelled", "The app left the room.");
    }

    const bridgeRoom: BridgeRoom = {
      doc,
      awareness,
      synced,
      lost: () => lost,
      onLost: (listener) => {
        lostListeners.add(listener);
        return () => lostListeners.delete(listener);
      },
      onConnection: (listener) => {
        connectionListeners.add(listener);
        return () => connectionListeners.delete(listener);
      },
      onProblem: (listener) => {
        problemListeners.add(listener);
        return () => problemListeners.delete(listener);
      },
      close,
    };

    const session: FileRoomSession = {
      room: bridgeRoom,
      started() {
        started = true;
        tell();
        void maybeLoad();
      },
      admit() {
        if (role === "edit" && !lost) return true;
        if (!readOnlySaid) {
          readOnlySaid = true;
          emit({ type: "problem", code: "read_only", message: "You can see this file but not change it." });
        }
        return false;
      },
      async serialized(asking, data) {
        serializing.get(asking)?.resolve(data);
        serializing.delete(asking);
      },
      serializeFailed(asking, message) {
        serializing.get(asking)?.reject(new MistyError("internal", message));
        serializing.delete(asking);
      },
      close,
    };
    return session;
  };
}

function asProblem(cause: unknown): MistyError {
  if (cause instanceof MistyError) return cause;
  const message = cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
  return new MistyError("internal", message || "The live room couldn't be reached.");
}
