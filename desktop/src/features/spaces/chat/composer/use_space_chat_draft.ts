import { spacesAPI } from "@/features/spaces/api/api";
import type { MessageAttachment, SpaceMessageArtifact } from "@/features/spaces/api/dto/entities";
import { useCallback, useMemo, useSyncExternalStore } from "react";
import { readAPISessionGeneration } from "@/api/client/session";
import type { Dispatch, SetStateAction } from "react";
import type { LibraryUploadResult } from "@/features/spaces/api/dto/entities";
import { MAX_CHAT_ATTACHMENTS } from "@misty/work/spaces/upload_limits";
type DraftState = {
  text: string;
  selectedArtifacts: SpaceMessageArtifact[];
  pendingAttachments: MessageAttachment[];
  replyToMessageId: string;
  attachmentUploading: boolean;
};
const emptyDraft = (): DraftState => ({
  text: "",
  selectedArtifacts: [],
  pendingAttachments: [],
  replyToMessageId: "",
  attachmentUploading: false,
});
const emptySnapshot = emptyDraft();
const drafts = new Map<string, DraftState>();
const listenersByKey = new Map<string, Set<() => void>>();
let generation = -1;

function notifyKey(key: string) {
  const group = listenersByKey.get(key);
  if (!group) return;
  for (const listener of group) listener();
}

function subscribeKey(key: string, listener: () => void) {
  let group = listenersByKey.get(key);
  if (!group) {
    group = new Set();
    listenersByKey.set(key, group);
  }
  group.add(listener);
  return () => {
    const active = listenersByKey.get(key);
    if (!active) return;
    active.delete(listener);
    if (active.size === 0) listenersByKey.delete(key);
  };
}

/** Sets the reply target for a Social Chat draft without subscribing the caller to text keystrokes. */
export function setSpaceChatReplyTo(
  spaceId: string,
  conversationId: string,
  replyToMessageId: string,
) {
  const session = readAPISessionGeneration();
  if (session !== generation) {
    drafts.clear();
    generation = session;
  }
  const key = JSON.stringify([session, spaceId, conversationId]);
  const current = drafts.get(key) ?? emptyDraft();
  if (current.replyToMessageId === replyToMessageId) return;
  drafts.set(key, { ...current, replyToMessageId });
  notifyKey(key);
}

export function useSpaceChatDraft(spaceId: string, conversationId = "") {
  const session = readAPISessionGeneration();
  if (session !== generation) {
    drafts.clear();
    generation = session;
  }
  const key = JSON.stringify([session, spaceId, conversationId]);
  const subscribe = useCallback((listener: () => void) => subscribeKey(key, listener), [key]);
  const getSnapshot = useCallback(() => drafts.get(key) ?? emptySnapshot, [key]);
  const state = useSyncExternalStore(subscribe, getSnapshot);
  const setters = useMemo(() => {
    const setter =
      <K extends keyof DraftState>(field: K): Dispatch<SetStateAction<DraftState[K]>> =>
      (value) => {
        if (readAPISessionGeneration() !== session) return;
        const current = drafts.get(key) ?? emptyDraft();
        const next =
          typeof value === "function"
            ? (value as (old: DraftState[K]) => DraftState[K])(current[field])
            : value;
        if (Object.is(current[field], next)) return;
        drafts.set(key, { ...current, [field]: next });
        notifyKey(key);
      };
    return {
      setText: setter("text"),
      setSelectedArtifacts: setter("selectedArtifacts"),
      setPendingAttachments: setter("pendingAttachments"),
      setReplyToMessageId: setter("replyToMessageId"),
      setAttachmentUploading: setter("attachmentUploading"),
    };
  }, [key, session]);
  const { text, selectedArtifacts, pendingAttachments, replyToMessageId, attachmentUploading } =
    state;
  const {
    setText,
    setSelectedArtifacts,
    setPendingAttachments,
    setReplyToMessageId,
    setAttachmentUploading,
  } = setters;
  const attachmentSlotsLeft = Math.max(
    0,
    MAX_CHAT_ATTACHMENTS - pendingAttachments.length - selectedArtifacts.length,
  );
  const reset = useCallback(() => {
    setText("");
    setSelectedArtifacts([]);
    setPendingAttachments([]);
    setReplyToMessageId("");
  }, [setText, setSelectedArtifacts, setPendingAttachments, setReplyToMessageId]);
  const discard = useCallback(
    (attachments: MessageAttachment[]) => {
      if (session !== readAPISessionGeneration()) return;
      for (const attachment of attachments)
        void spacesAPI
          .discardUnsentAttachment(spaceId, attachment.upload_id)
          .catch(() => undefined);
    },
    [session, spaceId],
  );
  const removeAttachment = useCallback(
    (attachment: MessageAttachment) => {
      setPendingAttachments((current) => current.filter((item) => item.id !== attachment.id));
      discard([attachment]);
    },
    [discard, setPendingAttachments],
  );
  const upload = useCallback(
    async (sends: Array<(conversationId?: string) => Promise<LibraryUploadResult>>) => {
      if (sends.length === 0 || attachmentUploading || attachmentSlotsLeft === 0) return;
      setAttachmentUploading(true);
      const uploaded: MessageAttachment[] = [];
      try {
        for (const send of sends.slice(0, attachmentSlotsLeft)) {
          if (session !== readAPISessionGeneration()) return;
          const result = await send(conversationId || undefined);
          if (session !== readAPISessionGeneration()) return;
          if (result.attachment) uploaded.push(result.attachment);
        }
        setPendingAttachments((current) => [...current, ...uploaded]);
      } catch (error) {
        discard(uploaded);
        throw error;
      } finally {
        setAttachmentUploading(false);
      }
    },
    [
      session,
      attachmentSlotsLeft,
      attachmentUploading,
      conversationId,
      discard,
      setAttachmentUploading,
      setPendingAttachments,
    ],
  );
  const uploadAttachments = useCallback(
    (paths: string[]) =>
      upload(
        paths.map(
          (path) => (conversation?: string) =>
            spacesAPI.uploadLibraryPath(spaceId, path, "attachment", {
              conversationId: conversation,
            }),
        ),
      ),
    [spaceId, upload],
  );
  const attachArtifacts = useCallback(
    (artifacts: SpaceMessageArtifact[]) =>
      setSelectedArtifacts((current) => {
        const known = new Set(current.map((artifact) => artifact.id));
        const added = artifacts.filter((artifact) => !known.has(artifact.id));
        return [...current, ...added.slice(0, attachmentSlotsLeft)];
      }),
    [attachmentSlotsLeft, setSelectedArtifacts],
  );
  const removeArtifact = useCallback(
    (id: string) =>
      setSelectedArtifacts((current) => current.filter((artifact) => artifact.id !== id)),
    [setSelectedArtifacts],
  );
  const attachFiles = useCallback(
    (files: File[]) =>
      upload(
        files.map(
          (file) => (conversation?: string) =>
            spacesAPI.uploadLibraryBlob(spaceId, file, file.name, "attachment", {
              conversationId: conversation,
            }),
        ),
      ),
    [spaceId, upload],
  );
  return useMemo(
    () => ({
      text,
      setText,
      selectedArtifacts,
      removeArtifact,
      pendingAttachments,
      setPendingAttachments,
      removeAttachment,
      replyToMessageId,
      setReplyToMessageId,
      attachmentUploading,
      attachmentSlotsLeft,
      isEmpty: !text.trim() && pendingAttachments.length === 0 && selectedArtifacts.length === 0,
      reset,
      uploadAttachments,
      attachArtifacts,
      attachFiles,
    }),
    [
      setText,
      setPendingAttachments,
      setReplyToMessageId,
      attachmentSlotsLeft,
      attachmentUploading,
      pendingAttachments,
      removeAttachment,
      replyToMessageId,
      reset,
      selectedArtifacts,
      removeArtifact,
      text,
      uploadAttachments,
      attachArtifacts,
      attachFiles,
    ],
  );
}
export type SpaceChatDraft = ReturnType<typeof useSpaceChatDraft>;
