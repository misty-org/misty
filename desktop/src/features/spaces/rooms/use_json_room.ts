import { useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import type { Awareness } from "y-protocols/awareness";
import * as Y from "yjs";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { followAgentVersions, mergeSaved } from "./agent_versions";
import { openJsonRoom, type JsonCodec, type JsonRoom } from "./json_room";

export interface RoomCodec extends JsonCodec {
  mime: string;
}

export type OpenedRoom =
  | { state: "loading" }
  | { state: "failed"; error: string; retry(): void }
  | {
      state: "ready";
      doc: Y.Doc;
      awareness: Awareness | null;
      live: boolean;
      editable: boolean;
      unsaved: boolean;
      room: JsonRoom | null;
    };

const SAVE_AFTER_MS = 1_500;

const failure = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

export function useJsonRoom(artifact: Artifact, appId: string, codec: RoomCodec): OpenedRoom {
  const spaceId = artifact.space_id;
  const codecRef = useRef(codec);
  codecRef.current = codec;
  const version = useRef(artifact.current_version);
  version.current = artifact.current_version;
  const [liveFailed, setLiveFailed] = useState(false);
  const [round, setRound] = useState(0);
  const [opened, setOpened] = useState<OpenedRoom>({ state: "loading" });
  const live = !liveFailed;

  useEffect(() => {
    if (!live) return;
    const controller = new AbortController();
    let room: JsonRoom | null = null;
    let off: (() => void) | undefined;
    setOpened({ state: "loading" });
    void openJsonRoom(
      spaceId,
      artifact.id,
      appId,
      {
        load: (doc, text) => codecRef.current.load(doc, text),
        save: (doc) => codecRef.current.save(doc),
        state: codecRef.current.state,
      },
      {
        signal: controller.signal,
        version: version.current,
        notice: (message) => notify({ message, tone: "error" }),
      },
    ).then(
      (made) => {
        if (controller.signal.aborted) {
          made.close();
          return;
        }
        room = made;
        const publish = () => {
          const now = made.state();
          if (!now.loaded) return;
          setOpened({
            state: "ready",
            doc: made.room.doc,
            awareness: made.room.awareness,
            live: true,
            editable: now.editable,
            unsaved: now.unsaved,
            room: made,
          });
        };
        off = made.onState(publish);
        publish();
      },
      (cause: unknown) => {
        if (controller.signal.aborted) return;
        notify({
          message: `${failure(cause, "The live room couldn't be reached.")} Opened as your own copy.`,
          tone: "error",
        });
        setLiveFailed(true);
      },
    );
    return () => {
      controller.abort();
      off?.();
      room?.close();
    };
  }, [live, spaceId, artifact.id, appId, round]);

  useEffect(() => {
    if (live) return;
    let current = true;
    const doc = new Y.Doc();
    let timer: number | undefined;
    let saving = Promise.resolve();
    let dirty = false;
    let savedVersion = 0;
    let sending = false;
    let loaded!: () => void;
    const ready = new Promise<void>((resolve) => {
      loaded = resolve;
    });
    setOpened({ state: "loading" });
    const showUnsaved = (unsaved: boolean) => {
      if (!current) return;
      setOpened((now) =>
        now.state === "ready" && now.unsaved !== unsaved ? { ...now, unsaved } : now,
      );
    };
    const save = () => {
      window.clearTimeout(timer);
      saving = saving.then(async () => {
        if (!dirty) return;
        try {
          // Saving before an agent's version is taken in would save over it.
          await agents?.caughtUp();
          if (!dirty) return;
          dirty = false;
          sending = true;
          const saved = await artifactsAPI
            .saveVersion(
              spaceId,
              artifact.id,
              new Blob([codecRef.current.save(doc)], { type: codecRef.current.mime }),
            )
            .finally(() => {
              sending = false;
            });
          savedVersion = saved.current_version;
          announceArtifact(saved);
          if (!dirty) showUnsaved(false);
        } catch {
          notify({ message: `${artifact.name} couldn't be saved.`, tone: "error" });
        }
      });
    };
    const saveSoon = () => {
      dirty = true;
      showUnsaved(true);
      window.clearTimeout(timer);
      timer = window.setTimeout(save, SAVE_AFTER_MS);
    };
    const onUpdate = (_update: Uint8Array, origin: unknown) => {
      if (origin !== "load") saveSoon();
    };
    const { state: stateOf } = codecRef.current;
    const agents = stateOf
      ? followAgentVersions({
          spaceId,
          fileId: artifact.id,
          from: version.current,
          take: async (bytes, taken) => {
            await ready;
            const more = mergeSaved(doc, stateOf(new TextDecoder().decode(bytes)), "load");
            // Left meanwhile: the save on its way out takes it along.
            if (!current) return;
            // A save that is newer, or on its way, went out without the agent's words.
            if (more || sending || taken < savedVersion) return saveSoon();
            // The file has all of it already, saved by the agent.
            window.clearTimeout(timer);
            dirty = false;
            showUnsaved(false);
          },
          failed: () =>
            notify({
              message: `What an agent just changed in ${artifact.name} couldn't be loaded.`,
              tone: "error",
            }),
        })
      : null;
    void (async () => {
      try {
        const text = await (await artifactsAPI.content(spaceId, artifact.id)).text();
        if (!current) return;
        doc.transact(() => codecRef.current.load(doc, text), "load");
        doc.on("update", onUpdate);
        loaded();
        setOpened({
          state: "ready",
          doc,
          awareness: null,
          live: false,
          editable: true,
          unsaved: false,
          room: null,
        });
      } catch (cause) {
        if (current)
          setOpened({
            state: "failed",
            error: failure(cause, `${artifact.name} couldn't open.`),
            retry: () => setRound((value) => value + 1),
          });
      }
    })();
    return () => {
      current = false;
      doc.off("update", onUpdate);
      if (dirty) save();
      void saving.finally(() => {
        agents?.stop();
        doc.destroy();
      });
    };
  }, [live, spaceId, artifact.id, artifact.name, round]);

  return opened;
}
