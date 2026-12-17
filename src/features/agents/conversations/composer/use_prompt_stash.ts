// Shortcut and restore behavior adapted from T3 Code apps/web/src/components/chat/useComposerStash.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { useState, type KeyboardEvent, type RefObject } from "react";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useMistyDraftAttachments } from "./draft_attachments";
import { deleteMistyImage } from "./misty_image_attachments";
import {
  emptyStash,
  readThreadDraft,
  updatePromptStash,
  type PromptStashEntry,
} from "./prompt_stash";

export function usePromptStash(input: {
  accountId: string;
  scope: string;
  conversationId: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  setDraft: (value: string) => void;
  reply: PromptStashEntry["reply"];
  setReply: (reply: PromptStashEntry["reply"]) => void;
  browserAttached: boolean;
  reportError: (message: string) => void;
}) {
  const { accountId, scope, conversationId, reply, reportError } = input;
  const entries = useMistyDraftAttachments((state) =>
    state.accountId === accountId ? (state.stashes[scope] ?? emptyStash) : emptyStash,
  );
  const generation = useMistyDraftAttachments((state) => state.generation);
  const [menu, setMenu] = useState("");
  const setOpen = (open: boolean) => setMenu(open ? scope : "");
  const apply = (kind: "stash" | "restore" | "delete", id = "") => {
    const store = useMistyStore.getState();
    if (store.accountId !== accountId || !input.textareaRef.current?.isConnected) return;
    if (kind === "stash" && input.browserAttached) {
      reportError("Remove the live browser before stashing this prompt.");
      return;
    }
    const prompt = readThreadDraft(store, scope);
    const result = updatePromptStash(
      { accountId, scope, conversationId, generation },
      kind === "delete"
        ? { kind, id }
        : kind === "restore"
          ? { kind, id, prompt, reply }
          : { kind, prompt, reply },
    );
    if ("error" in result) {
      setOpen(false);
      reportError(result.error);
      return;
    }
    reportError("");
    if ("deleted" in result) {
      if (entries.length === 1) setOpen(false);
      for (const file of result.deleted)
        void deleteMistyImage(file).catch(() =>
          reportError("Couldn't remove the local attachment."),
        );
      return;
    }
    setOpen(false);
    input.setDraft(result.prompt);
    input.setReply(result.reply);
    const element = input.textareaRef.current;
    requestAnimationFrame(() => {
      if (
        element?.isConnected &&
        input.textareaRef.current === element &&
        element.value === result.prompt
      ) {
        element.focus();
        element.setSelectionRange(result.prompt.length, result.prompt.length);
      }
    });
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return false;
    // Enter held through a keyboard restore must never immediately submit the result.
    if (event.key === "Enter" && event.repeat && !event.shiftKey) {
      event.preventDefault();
      return true;
    }
    if (
      event.key.toLowerCase() !== "s" ||
      !(event.metaKey || event.ctrlKey) ||
      event.altKey ||
      event.shiftKey
    )
      return false;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return true;
    if (
      event.currentTarget.value.trim() ||
      reply?.text ||
      useMistyDraftAttachments.getState().drafts[conversationId]?.length
    )
      apply("stash");
    else if (entries.length === 1) apply("restore", entries[0].id);
    else if (entries.length) setOpen(true);
    else reportError("Write a prompt or attach a file to stash it.");
    return true;
  };
  return {
    onKeyDown,
    stash: () => apply("stash"),
    menu: {
      entries,
      open: menu === scope,
      onOpenChange: setOpen,
      onRestore: (id: string) => apply("restore", id),
      onDelete: (id: string) => apply("delete", id),
    },
  };
}
