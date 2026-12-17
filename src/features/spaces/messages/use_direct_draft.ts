import { create } from "zustand";
import { readAPISessionGeneration } from "@/api/client/session";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { directBody, directError, type DirectReply } from "./direct_reply";
import type { Direct, DirectSend } from "./social_api";

type FileCopy = Pick<Artifact, "id" | "name" | "current_version">;
interface Draft {
  owner: string;
  text: string;
  attachment?: FileCopy;
  reply?: DirectReply;
  sending?: boolean;
  unsure?: DirectSend;
}

// Personal messages are global across modes. Never put unsent text, file names
// or retry nonces in persistent storage or in a shared Space's channel drafts.
const useDrafts = create<Map<string, Draft>>(() => new Map());

export function pruneDirectDrafts(remaining?: readonly Direct[]) {
  const drafts = useDrafts.getState();
  if (!drafts.size) return;
  const allowed = new Set(remaining?.map((dm) => dm.id));
  const next = new Map([...drafts].filter(([id]) => allowed.has(id)));
  if (next.size !== drafts.size) useDrafts.setState(next, true);
}

export function useDirectDraft(me: string, id: string) {
  const session = readAPISessionGeneration();
  const owner = me + ":" + session;
  const snapshot = useDrafts((state) => state.get(id));
  const draft: Draft = snapshot?.owner === owner ? snapshot : { owner, text: "" };
  const { text, attachment, reply, sending, unsure } = draft;
  const body = directBody(text, reply);
  const error = directError(body);

  // Two panes can show one conversation. A late request must never clear a
  // newer draft or resurrect an entry removed by logout or revoked access.
  function replace(expected: Draft | undefined, next?: Draft) {
    const drafts = useDrafts.getState();
    if (session !== readAPISessionGeneration() || drafts.get(id) !== expected) return false;
    const changed = new Map(drafts);
    if (next && (next.text || next.attachment || next.reply)) changed.set(id, next);
    else changed.delete(id);
    useDrafts.setState(changed, true);
    return true;
  }

  function beginSend() {
    if (sending || error || (!text.trim() && !attachment)) return;
    const message = unsure ?? {
      body,
      client_nonce: crypto.randomUUID(),
      attachments: attachment
        ? [{ artifact_id: attachment.id, version: attachment.current_version }]
        : [],
    };
    const pending = { ...draft, sending: true };
    if (!replace(snapshot, pending)) return;
    return {
      message,
      finish: (sent: boolean) =>
        replace(pending, sent ? undefined : { owner, text, attachment, reply, unsure: message }),
    };
  }
  return {
    text,
    attachment,
    reply,
    error,
    sending: !!sending,
    unsure,
    setReply: (next?: DirectReply) =>
      !sending && replace(snapshot, { owner, text, attachment, reply: next }),
    setText: (value: string) =>
      !sending && replace(snapshot, { owner, text: value, attachment, reply }),
    setAttachment: (file?: FileCopy) =>
      !sending && replace(snapshot, { owner, text, attachment: file, reply }),
    beginSend,
  };
}
