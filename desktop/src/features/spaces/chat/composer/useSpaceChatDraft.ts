import { spacesAPI } from "@features/spaces/api/api";
import type { AttachmentPatch } from "@features/spaces/api/attachments";
import type { MessageAttachment, SpaceMessageArtifact } from "@features/spaces/api/dto/entities";
import { useCallback, useMemo, useSyncExternalStore } from "react";
import { readAPISessionGeneration } from "@api/client/session";
import type { Dispatch, SetStateAction } from "react";
import type { LibraryUploadResult } from "@features/spaces/api/dto/entities";
import { classifyAttachment } from "@misty/live/spaces/attachmentKinds";
import { MAX_CHAT_ATTACHMENTS } from "@misty/live/spaces/uploadLimits";
type DraftState = {
  text: string;
  selectedArtifacts: SpaceMessageArtifact[];
  pendingAttachments: MessageAttachment[];
  attachmentPreviews: Record<string, string>;
  replyToMessageId: string;
  replyNotify: boolean;
  attachmentUploading: boolean;
};
const emptyDraft = (): DraftState => ({
  text: "",
  selectedArtifacts: [],
  pendingAttachments: [],
  attachmentPreviews: {},
  replyToMessageId: "",
  replyNotify: true,
  attachmentUploading: false,
});
const emptySnapshot = emptyDraft();
const drafts = new Map<string, DraftState>();
const listenersByKey = new Map<string, Set<() => void>>();
const allDraftListeners = new Set<() => void>();
let draftsRevision = 0;
let generation = -1;

/** The signed-in session, with the drafts of any earlier one forgotten. */
function currentSession(): number {
  const session = readAPISessionGeneration();
  if (session !== generation) {
    drafts.clear();
    generation = session;
  }
  return session;
}

function draftKey(session: number, spaceId: string, conversationId: string): string {
  return JSON.stringify([session, spaceId, conversationId]);
}

function notifyKey(key: string) {
  draftsRevision += 1;
  const group = listenersByKey.get(key);
  if (group) {
    for (const listener of group) listener();
  }
  for (const listener of allDraftListeners) listener();
}

export interface ActiveChatDraftEntry {
  spaceId: string;
  conversationId: string;
  text: string;
  attachmentCount: number;
}

export function listSpaceChatDrafts(spaceId?: string): ActiveChatDraftEntry[] {
  const session = readAPISessionGeneration();
  if (session !== generation) return [];
  const out: ActiveChatDraftEntry[] = [];
  for (const [rawKey, value] of drafts.entries()) {
    if (!value.text.trim() && value.pendingAttachments.length === 0) continue;
    try {
      const parsed = JSON.parse(rawKey) as [number, string, string];
      if (parsed[0] !== session) continue;
      if (spaceId && parsed[1] !== spaceId) continue;
      if (parsed[2].startsWith("forum-new:")) continue;
      out.push({
        spaceId: parsed[1],
        conversationId: parsed[2],
        text: value.text,
        attachmentCount: value.pendingAttachments.length + value.selectedArtifacts.length,
      });
    } catch {
      // ignore malformed key
    }
  }
  return out;
}

export function clearSpaceChatDraft(spaceId: string, conversationId: string): string {
  const session = readAPISessionGeneration();
  if (session !== generation) return "";
  const key = draftKey(session, spaceId, conversationId);
  const prev = drafts.get(key)?.text ?? "";
  drafts.delete(key);
  notifyKey(key);
  return prev;
}

export function restoreSpaceChatDraft(spaceId: string, conversationId: string, text: string): void {
  const session = currentSession();
  const key = draftKey(session, spaceId, conversationId);
  const current = drafts.get(key) ?? emptyDraft();
  drafts.set(key, { ...current, text });
  notifyKey(key);
}

export function useSpaceChatDraftList(spaceId?: string): ActiveChatDraftEntry[] {
  const rev = useSyncExternalStore(
    (listener) => {
      allDraftListeners.add(listener);
      return () => {
        allDraftListeners.delete(listener);
      };
    },
    () => draftsRevision,
  );
  return useMemo(() => {
    void rev;
    return listSpaceChatDrafts(spaceId);
  }, [rev, spaceId]);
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
  const session = currentSession();
  const key = draftKey(session, spaceId, conversationId);
  const current = drafts.get(key) ?? emptyDraft();
  if (current.replyToMessageId === replyToMessageId) return;
  drafts.set(key, { ...current, replyToMessageId, replyNotify: true });
  notifyKey(key);
}

export function useSpaceChatDraft(
  spaceId: string,
  conversationId = "",
  uploadConversationId?: string,
) {
  const session = currentSession();
  const key = draftKey(session, spaceId, conversationId);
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
      setAttachmentPreviews: setter("attachmentPreviews"),
      setReplyToMessageId: setter("replyToMessageId"),
      setReplyNotify: setter("replyNotify"),
      setAttachmentUploading: setter("attachmentUploading"),
    };
  }, [key, session]);
  const {
    text,
    selectedArtifacts,
    pendingAttachments,
    attachmentPreviews,
    replyToMessageId,
    replyNotify,
    attachmentUploading,
  } = state;
  const {
    setText,
    setSelectedArtifacts,
    setPendingAttachments,
    setAttachmentPreviews,
    setReplyToMessageId,
    setReplyNotify,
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
    setAttachmentPreviews((current) => {
      for (const url of Object.values(current)) URL.revokeObjectURL(url);
      return {};
    });
    setReplyToMessageId("");
    setReplyNotify(true);
  }, [
    setText,
    setSelectedArtifacts,
    setPendingAttachments,
    setAttachmentPreviews,
    setReplyToMessageId,
    setReplyNotify,
  ]);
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
      setAttachmentPreviews((current) => {
        const url = current[attachment.id];
        if (!url) return current;
        URL.revokeObjectURL(url);
        const next = { ...current };
        delete next[attachment.id];
        return next;
      });
      discard([attachment]);
    },
    [discard, setPendingAttachments, setAttachmentPreviews],
  );
  const updateAttachment = useCallback(
    async (attachmentId: string, patch: AttachmentPatch) => {
      let previous: MessageAttachment | undefined;
      setPendingAttachments((current) =>
        current.map((item) => {
          if (item.id !== attachmentId) return item;
          previous = item;
          return { ...item, ...patch };
        }),
      );
      try {
        const saved = await spacesAPI.updateAttachment(spaceId, attachmentId, patch);
        setPendingAttachments((current) =>
          current.map((item) => (item.id === attachmentId ? { ...item, ...saved } : item)),
        );
      } catch (error) {
        if (previous) {
          const rollback = previous;
          setPendingAttachments((current) =>
            current.map((item) => (item.id === attachmentId ? rollback : item)),
          );
        }
        throw error;
      }
    },
    [spaceId, setPendingAttachments],
  );
  const upload = useCallback(
    async (
      sends: Array<{
        send: (conversationId?: string) => Promise<LibraryUploadResult>;
        previewBlob?: Blob;
      }>,
    ) => {
      if (sends.length === 0 || attachmentUploading || attachmentSlotsLeft === 0) return;
      setAttachmentUploading(true);
      const uploaded: MessageAttachment[] = [];
      const previews: Record<string, string> = {};
      try {
        for (const item of sends.slice(0, attachmentSlotsLeft)) {
          if (session !== readAPISessionGeneration()) return;
          const targetConversation =
            uploadConversationId !== undefined
              ? uploadConversationId || undefined
              : conversationId || undefined;
          const result = await item.send(targetConversation);
          if (session !== readAPISessionGeneration()) return;
          if (result.attachment) {
            uploaded.push(result.attachment);
            if (item.previewBlob) {
              const kind = classifyAttachment(
                result.attachment.display_name,
                result.attachment.mime_type || item.previewBlob.type,
              );
              if (kind === "image" || kind === "gif") {
                previews[result.attachment.id] = URL.createObjectURL(item.previewBlob);
              }
            }
          }
        }
        setPendingAttachments((current) => [...current, ...uploaded]);
        if (Object.keys(previews).length > 0) {
          setAttachmentPreviews((current) => ({ ...current, ...previews }));
        }
      } catch (error) {
        for (const url of Object.values(previews)) URL.revokeObjectURL(url);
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
      uploadConversationId,
      discard,
      setAttachmentUploading,
      setPendingAttachments,
      setAttachmentPreviews,
    ],
  );
  const uploadAttachments = useCallback(
    (paths: string[]) =>
      upload(
        paths.map((path) => ({
          send: (conversation?: string) =>
            spacesAPI.uploadLibraryPath(spaceId, path, "attachment", {
              conversationId: conversation,
            }),
        })),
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
        files.map((file) => ({
          previewBlob: file,
          send: (conversation?: string) =>
            spacesAPI.uploadLibraryBlob(spaceId, file, file.name, "attachment", {
              conversationId: conversation,
            }),
        })),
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
      attachmentPreviews,
      removeAttachment,
      updateAttachment,
      replyToMessageId,
      setReplyToMessageId,
      replyNotify,
      setReplyNotify,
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
      attachmentPreviews,
      setReplyToMessageId,
      attachmentSlotsLeft,
      attachmentUploading,
      pendingAttachments,
      removeAttachment,
      updateAttachment,
      replyToMessageId,
      replyNotify,
      setReplyNotify,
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
