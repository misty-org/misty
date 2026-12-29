import { FILE_META } from "@misty/runtime";
import * as Y from "yjs";
import { SpaceRequestError } from "@/features/spaces/api/api";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onVersionSaved } from "@/features/spaces/artifacts/artifact_events";

export interface AgentVersions {
  /** Waits until what agents saved so far is taken in. Throws while it can't be read. */
  caughtUp(): Promise<void>;
  stop(): void;
}

/**
 * Hands over what an agent saves of a file that is open, each version once. It didn't pass through the file's live room,
 * as what people type does. Of several at once only the newest is read: it was made from the ones before it.
 */
export function followAgentVersions(options: {
  spaceId: string;
  fileId: string;
  /** The version the file was opened at. */
  from: number;
  take(bytes: Uint8Array, version: number): Promise<void> | void;
  failed(cause: unknown): void;
}): AgentVersions {
  const { spaceId, fileId, take, failed } = options;
  const known = new Set([options.from]);
  let wanted = 0;
  let taken = 0;
  let stopped = false;
  let running: Promise<void> | null = null;

  const read = async () => {
    while (!stopped && taken < wanted) {
      const version = wanted;
      const bytes = await artifactsAPI.bytes(spaceId, fileId, version).catch((cause: unknown) => {
        // Gone from the history, or put in Trash. Waiting for it would hold up every save after it.
        if (cause instanceof SpaceRequestError && cause.status === 404) return null;
        throw cause;
      });
      if (stopped) return;
      taken = version;
      if (bytes) await take(bytes, version);
    }
  };
  const caughtUp = () =>
    (running ??= read().finally(() => {
      running = null;
    }));

  // A rename says the version the file already had, so only the first word of a version counts.
  const off = onVersionSaved(spaceId, fileId, (version, byAgent) => {
    if (known.has(version)) return;
    known.add(version);
    if (!byAgent || version <= wanted) return;
    wanted = version;
    void caughtUp().catch(failed);
  });

  return {
    caughtUp,
    stop() {
      stopped = true;
      off();
    },
  };
}

const NOTHING = new Uint8Array([0, 0]);

/** Merges a saved document into the open one. True when the open one says something that the saved one doesn't. */
export function mergeSaved(doc: Y.Doc, state: Uint8Array, origin: unknown): boolean {
  const saved = state.length ? state : NOTHING;
  Y.applyUpdate(doc, saved, origin);
  const all = Y.encodeStateAsUpdate(doc);
  const missing = Y.decodeUpdate(Y.diffUpdate(all, Y.encodeStateVectorFromUpdate(saved)));
  // That a room was filled from its file is said in the document too, and is no edit.
  if (
    missing.structs.some(
      (struct) =>
        !(struct instanceof Y.Skip) &&
        !(struct instanceof Y.Item && (struct.parent as unknown) === FILE_META),
    )
  )
    return true;
  const deleted = (update: Uint8Array) => Y.mergeDeleteSets([Y.decodeUpdate(update).ds]);
  return !Y.equalDeleteSets(deleted(all), deleted(saved));
}
