import { useLayoutEffect, useRef, useState } from "react";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { deleteMistyImage, uploadMistyImage } from "./misty_image_attachments";
import { maxMistyDraftAttachments } from "./misty_image_values";
import { validateSharedThreadAttachments } from "./rich_draft_context";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";
import {
  readMistyDraftAttachments,
  updateMistyDraftAttachments,
  useMistyDraftAttachments,
} from "./draft_attachments";

// T3's retry operates on the original file, even after returning to a thread.
// Weak keys keep those bytes out of persisted drafts and release them with the
// failed chip. Only an exact, live draft entry can authorize a retry.
const failedFiles = new WeakMap<MistyImageAttachment, File>();

export function useGlobalMistyAttachments(input: {
  activeConversationId: string;
  newConversation: () => Promise<string>;
  onError: (message: string) => void;
  sharedAccountId?: string;
  /** Optional additional owner check for a file prepared by a scoped tool. */
  canPrepare?: () => boolean;
}) {
  const [localAttachments, setLocalAttachments] = useState<MistyImageAttachment[]>([]);
  const local = useRef(localAttachments);
  const currentThread = useRef<string | undefined>(input.activeConversationId);
  const mount = useRef(0);
  useLayoutEffect(() => {
    currentThread.current = input.activeConversationId;
    return () => {
      currentThread.current = undefined;
      mount.current += 1;
    };
  }, [input.activeConversationId, input.sharedAccountId]);
  const shared = useMistyDraftAttachments(() =>
    readMistyDraftAttachments(input.sharedAccountId ?? "", input.activeConversationId),
  );
  const generation = useMistyDraftAttachments((state) => state.generation);
  const currentAccount = () =>
    !input.sharedAccountId ||
    (useMistyDraftAttachments.getState().accountId === input.sharedAccountId &&
      useMistyDraftAttachments.getState().generation === generation);
  const attachments = input.sharedAccountId ? shared : localAttachments;
  const read = (id: string) =>
    input.sharedAccountId ? readMistyDraftAttachments(input.sharedAccountId, id) : local.current;
  const setAttachments = (
    update: (items: MistyImageAttachment[]) => MistyImageAttachment[],
    conversationId = input.activeConversationId,
  ) => {
    if (input.sharedAccountId)
      updateMistyDraftAttachments(input.sharedAccountId, conversationId, update, generation);
    else {
      local.current = update(local.current);
      setLocalAttachments(local.current);
    }
  };

  const prepare = async (file: File, placeholder: MistyImageAttachment, conversationId: string) => {
    const { id, previewUrl } = placeholder;
    const pending = () =>
      currentAccount() &&
      read(conversationId).some((item) => item.id === id && item.state === "uploading");
    if (!pending()) return;
    const lostOwner = () => {
      if (!input.canPrepare || input.canPrepare()) return false;
      if (pending()) {
        URL.revokeObjectURL(previewUrl);
        setAttachments((items) => items.filter((item) => item.id !== id), conversationId);
      }
      return true;
    };
    const replace = (replacement: MistyImageAttachment) =>
      setAttachments(
        (items) => items.map((item) => (item.id === id ? replacement : item)),
        conversationId,
      );
    try {
      const uploaded = await uploadMistyImage(file, {
        conversationId,
        canSave: () => pending() && (input.canPrepare?.() ?? true),
        onProgress: (progress) => {
          if (pending()) replace({ ...placeholder, progress });
        },
      });
      if (lostOwner()) {
        URL.revokeObjectURL(uploaded.previewUrl);
        return;
      }
      if (!pending()) {
        if (currentAccount()) await deleteMistyImage(uploaded).catch(() => undefined);
        else URL.revokeObjectURL(uploaded.previewUrl);
        return;
      }
      URL.revokeObjectURL(previewUrl);
      replace(uploaded);
    } catch (error) {
      if (!pending() || lostOwner()) return;
      const reason = error instanceof Error ? error.message : "Misty could not prepare this file.";
      const failed: MistyImageAttachment = { ...placeholder, state: "failed", error: reason };
      failedFiles.set(failed, file);
      replace(failed);
      if (currentThread.current === conversationId) input.onError(reason);
    }
  };

  const addFiles = async (files: File[]) => {
    if (!currentAccount() || !files.length) return;
    let conversationId = input.activeConversationId;
    if (!conversationId) conversationId = await input.newConversation();
    if (!currentAccount()) return;
    const room = Math.max(0, maxMistyDraftAttachments - read(conversationId).length);
    const selected = files.slice(0, room);
    const sharedCheck = selected.length
      ? validateSharedThreadAttachments(
          selected.map((file) => ({ name: file.name, size: file.size, mime: file.type })),
        )
      : { ok: true as const };
    if (currentThread.current === conversationId)
      input.onError(
        files.length > room
          ? `You can attach up to ${maxMistyDraftAttachments} files.`
          : !sharedCheck.ok
            ? sharedCheck.reason
            : "",
      );
    if (!room || !sharedCheck.ok) return;
    const batch = selected.map((file) => ({
      file,
      placeholder: {
        id: `draft-${crypto.randomUUID()}`,
        name: file.name,
        mimeType: file.type as MistyImageAttachment["mimeType"],
        byteSize: file.size,
        width: 1,
        height: 1,
        previewUrl: URL.createObjectURL(file),
        state: "uploading",
        progress: 0,
      } satisfies MistyImageAttachment,
    }));
    // Reserve the entire selection before awaiting the first conversion. A
    // second paste cannot claim the remaining slots or send a partial batch.
    setAttachments((items) => [...items, ...batch.map((part) => part.placeholder)], conversationId);
    for (const { file, placeholder } of batch) await prepare(file, placeholder, conversationId);
  };
  const retry = async (attachment: MistyImageAttachment) => {
    const file = failedFiles.get(attachment);
    const conversationId = input.activeConversationId;
    if (!file || !currentAccount() || !read(conversationId).includes(attachment)) return;
    failedFiles.delete(attachment);
    const placeholder: MistyImageAttachment = {
      ...attachment,
      state: "uploading",
      progress: 0,
      error: undefined,
    };
    setAttachments((items) => items.map((item) => (item === attachment ? placeholder : item)));
    input.onError("");
    await prepare(file, placeholder, conversationId);
  };
  const remove = async (attachment: MistyImageAttachment) => {
    if (!currentAccount()) return;
    const current = read(input.activeConversationId).find((item) => item.id === attachment.id);
    if (!current) return;
    failedFiles.delete(current);
    setAttachments((items) => items.filter((item) => item.id !== attachment.id));
    await deleteMistyImage(current).catch(() => undefined);
  };
  // T3 replaces only the draft image being annotated. Keep the original in
  // place until both the edited original and model rendition have been stored.
  const edit = async (attachment: MistyImageAttachment, file: File) => {
    const conversationId = input.activeConversationId;
    const target = mount.current;
    const session = readAPISessionGeneration();
    const active = () =>
      currentAccount() &&
      !isAPISessionTransitioning() &&
      readAPISessionGeneration() === session &&
      currentThread.current === conversationId &&
      mount.current === target &&
      read(conversationId).includes(attachment);
    if (
      !conversationId ||
      !active() ||
      attachment.state !== "ready" ||
      !attachment.previewUrl.startsWith("blob:") ||
      !attachment.mimeType.startsWith("image/") ||
      !file.type.startsWith("image/")
    )
      throw new Error("Reopen this draft image before saving.");
    const replacement = await uploadMistyImage(file, { conversationId, canSave: active });
    if (!active()) {
      if (
        currentAccount() &&
        !isAPISessionTransitioning() &&
        readAPISessionGeneration() === session
      ) {
        await deleteMistyImage(replacement).catch(() => undefined);
      } else URL.revokeObjectURL(replacement.previewUrl);
      throw new Error("This image is no longer in the open draft.");
    }
    setAttachments((items) => items.map((item) => (item === attachment ? replacement : item)));
    await deleteMistyImage(attachment).catch(() => undefined);
  };
  const consume = () => {
    const sent = read(input.activeConversationId);
    if (!currentAccount() || sent.some((item) => item.state !== "ready")) return [];
    setAttachments(() => []);
    sent.forEach(
      (item) => item.previewUrl.startsWith("blob:") && URL.revokeObjectURL(item.previewUrl),
    );
    return sent;
  };
  return { attachments, addFiles, remove, consume, retry, edit };
}
