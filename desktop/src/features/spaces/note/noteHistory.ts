import * as Y from "yjs";
import type { NoteHistoryHost } from "@features/spaces/note/noteEditor";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { noteCodec, readNoteFile, saveNote } from "./noteCodec";

const NAMES = "versionNames";
const KEPT_STATES = 16;

function nameOf(doc: Y.Doc, version: number): string | undefined {
  const kept = doc.getMap<unknown>(NAMES).get(String(version));
  const name = kept && typeof kept === "object" ? (kept as { name?: unknown }).name : undefined;
  return typeof name === "string" && name.trim() ? name.trim() : undefined;
}

/** The saved versions of a note. Names people gave them live in the note itself. */
export function noteHistory(options: {
  artifact(): Artifact;
  doc: Y.Doc;
  me: string;
  nameOf(userId: string): string;
}): NoteHistoryHost {
  const { artifact, doc, me } = options;
  const states = new Map<string, Uint8Array>();
  return {
    async list() {
      const { space_id: space, id } = artifact();
      const versions = await artifactsAPI.versions(space, id);
      const newest = Math.max(...versions.map((version) => version.version));
      return versions.map((version) => ({
        id: String(version.version),
        at: Date.parse(version.created_at),
        by: version.saved_by_user_id ? options.nameOf(version.saved_by_user_id) : undefined,
        actorKind: version.actor_kind,
        actorAgentLabel: version.actor_agent_label,
        actorConversationId: version.actor_conversation_id,
        actorBotId: version.actor_bot_id,
        actorRunId: version.actor_run_id,
        name: nameOf(doc, version.version),
        current: version.version === newest,
      }));
    },
    async state(version) {
      const kept = states.get(version);
      if (kept) return kept;
      const { space_id: space, id } = artifact();
      const state = readNoteFile(
        await (await artifactsAPI.content(space, id, Number(version))).text(),
      );
      const whole = state.length ? state : Y.encodeStateAsUpdate(new Y.Doc());
      states.set(version, whole);
      while (states.size > KEPT_STATES) states.delete(states.keys().next().value as string);
      return whole;
    },
    async name(name) {
      const { space_id: space, id } = artifact();
      const saved = await artifactsAPI.saveVersion(
        space,
        id,
        new Blob([saveNote(doc)], { type: noteCodec.mime }),
      );
      announceArtifact(saved);
      doc.transact(
        () =>
          doc
            .getMap<unknown>(NAMES)
            .set(String(saved.current_version), { name, at: Date.now(), by: me, kind: "named" }),
        "history",
      );
    },
  };
}
