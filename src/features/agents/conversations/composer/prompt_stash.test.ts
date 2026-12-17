import { beforeEach, afterEach, expect, it, vi } from "vitest";
import {
  readMistyDraftAttachments,
  resetMistyDraftAttachments,
  updateMistyDraftAttachments,
  useMistyDraftAttachments,
} from "./draft_attachments";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";
import {
  MAX_STASH_ENTRIES,
  readThreadDraft,
  threadDraftKey,
  updatePromptStash,
  writeThreadDraft,
} from "./prompt_stash";

const place = {
  spaceId: "personal",
  channelId: "channel",
  threadId: "thread",
  agentId: "agent",
  projectId: "project",
};
const scope = threadDraftKey("a", place);
const target = { accountId: "a", conversationId: place.threadId, generation: 1, scope };
const image: MistyImageAttachment = {
  id: "attachment",
  state: "ready",
  previewUrl: "blob:preview",
  byteSize: 12,
  width: 1,
  height: 1,
  name: "one.png",
  mimeType: "image/png",
};
const entries = () => useMistyDraftAttachments.getState().stashes[scope] ?? [];
const attachments = () => readMistyDraftAttachments("a", place.threadId);
beforeEach(() => {
  vi.stubGlobal("URL", { revokeObjectURL: vi.fn() });
  useMistyDraftAttachments.setState({ accountId: "a", generation: 1, stashes: {}, drafts: {} });
});
afterEach(() => vi.unstubAllGlobals());

it("stashes excerpt-only drafts and protects distinct comments on identical text", () => {
  const quote = { text: "quoted", mine: false, comment: "look here" };
  const reply = { text: quote.text, mine: false, quotes: [quote] };
  expect(updatePromptStash(target, { kind: "stash", prompt: "", reply })).toEqual({ prompt: "" });
  const id = entries()[0].id;
  expect(
    updatePromptStash(target, {
      kind: "restore",
      id,
      prompt: "",
      reply: { ...reply, quotes: [{ ...quote, comment: "wait" }] },
    }),
  ).toHaveProperty("error");
  expect(updatePromptStash(target, { kind: "restore", id, prompt: "new" })).toEqual({
    prompt: "new",
    reply,
  });
  expect(entries()).toEqual([]);
});

it("keeps the external handoff and isolates a restored draft from other panes, Spaces, and accounts", () => {
  const other = threadDraftKey("a", { ...place, spaceId: "shared" });
  expect(readThreadDraft({ query: "from a selection" }, scope)).toBe("from a selection");
  const first = writeThreadDraft({}, scope, "personal");
  for (const key of [
    other,
    threadDraftKey("a", { ...place, channelId: "elsewhere" }),
    threadDraftKey("b", place),
  ]) {
    expect(readThreadDraft(first, key)).toBe("");
  }
  const second = writeThreadDraft(first, other, "shared");
  const cleared = writeThreadDraft(second, other, "");
  expect(readThreadDraft(cleared, scope)).toBe("personal");
  expect(readThreadDraft(cleared, other)).toBe("");
});

it("moves ready file handles and the quoted reply, preserving indentation and appending to existing text", () => {
  const reply = { text: "quoted", mine: true };
  updateMistyDraftAttachments("a", place.threadId, () => [image]);
  expect(updatePromptStash(target, { kind: "stash", prompt: "  indented  ", reply })).toEqual({
    prompt: "",
  });
  expect(attachments()).toEqual([]);
  const id = entries()[0].id;
  expect(
    updatePromptStash({ ...target, scope: "other" }, { kind: "restore", prompt: "", id }),
  ).toHaveProperty("error");
  expect(
    updatePromptStash(target, {
      kind: "restore",
      prompt: "",
      id,
      reply: { text: "different", mine: false },
    }),
  ).toHaveProperty("error");
  expect(updatePromptStash(target, { kind: "restore", prompt: "keep this   ", id })).toEqual({
    prompt: "keep this\n\n  indented",
    reply,
  });
  expect(attachments()).toEqual([image]);
  expect(entries()).toEqual([]);
  expect(URL.revokeObjectURL).not.toHaveBeenCalled();
  expect(updatePromptStash(target, { kind: "delete", id })).toHaveProperty("error");
});

it("refuses pending context, full stashes, and oversized restores without discarding data", () => {
  updateMistyDraftAttachments("a", place.threadId, () => [{ ...image, state: "uploading" }]);
  expect(updatePromptStash(target, { kind: "stash", prompt: "pending" })).toHaveProperty("error");
  expect(attachments()).toHaveLength(1);
  updateMistyDraftAttachments("a", place.threadId, () => [image]);
  for (let index = 0; index < MAX_STASH_ENTRIES; index++)
    updatePromptStash(target, { kind: "stash", prompt: String(index) });
  expect(updatePromptStash(target, { kind: "stash", prompt: "full" })).toHaveProperty("error");
  expect(entries().at(-1)?.prompt).toBe("0");
  const id = entries().at(-1)!.id;
  updateMistyDraftAttachments("a", place.threadId, () => [image, image, image, image]);
  expect(updatePromptStash(target, { kind: "restore", id, prompt: "" })).toHaveProperty("error");
  expect(entries()).toHaveLength(MAX_STASH_ENTRIES);
  expect(updatePromptStash(target, { kind: "delete", id })).toEqual({ deleted: [image] });
  expect(attachments()).toHaveLength(4);
});

it("revokes stashed previews on account change and rejects stale actions after returning", () => {
  updateMistyDraftAttachments("a", place.threadId, () => [image]);
  updatePromptStash(target, { kind: "stash", prompt: "keep private" });
  resetMistyDraftAttachments("b");
  expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:preview");
  resetMistyDraftAttachments("a");
  expect(entries()).toEqual([]);
  expect(updatePromptStash(target, { kind: "stash", prompt: "old callback" })).toHaveProperty(
    "error",
  );
});
