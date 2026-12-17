import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";
import {
  readMistyDraftAttachments,
  resetMistyDraftAttachments,
  updateMistyDraftAttachments,
} from "./draft_attachments";
import { uploadMistyImage, deleteMistyImage } from "./misty_image_attachments";
import { useGlobalMistyAttachments } from "./use_global_misty_attachments";

vi.mock("./misty_image_attachments", () => ({
  uploadMistyImage: vi.fn(),
  deleteMistyImage: vi.fn(async () => {}),
}));

const picture = (id: string): MistyImageAttachment => ({
  id,
  name: id + ".png",
  mimeType: "image/png",
  byteSize: 24,
  width: 32,
  height: 24,
  previewUrl: "blob:" + id,
  state: "ready",
});
const file = new File(["edited"], "after.png", { type: "image/png" });
const before = picture("before");
const after = picture("after");
const sibling = picture("sibling");

function open() {
  return renderHook(
    ({ id }) =>
      useGlobalMistyAttachments({
        activeConversationId: id,
        newConversation: async () => id,
        sharedAccountId: "me",
        onError: vi.fn(),
      }),
    { initialProps: { id: "thread" } },
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  resetMistyDraftAttachments("me");
  updateMistyDraftAttachments("me", "thread", () => [sibling, before]);
});
afterEach(() => {
  cleanup();
  resetMistyDraftAttachments("");
});

it("replaces only the edited draft slot after preparing a local rendition", async () => {
  vi.mocked(uploadMistyImage).mockResolvedValueOnce(after);
  const { result } = open();
  await act(() => result.current.edit(before, file));
  expect(uploadMistyImage).toHaveBeenCalledWith(
    file,
    expect.objectContaining({ conversationId: "thread" }),
  );
  expect(result.current.attachments).toEqual([sibling, after]);
  expect(deleteMistyImage).toHaveBeenCalledExactlyOnceWith(before);
});

it("keeps the original on write failure and rejects a stale attachment with the same id", async () => {
  vi.mocked(uploadMistyImage).mockRejectedValueOnce(new Error("No disk space"));
  const { result } = open();
  await expect(result.current.edit({ ...before }, file)).rejects.toThrow("Reopen this draft");
  await expect(result.current.edit(before, file)).rejects.toThrow("No disk space");
  expect(result.current.attachments[1]).toBe(before);
  expect(deleteMistyImage).not.toHaveBeenCalled();
});

it.each(["thread switch", "draft removed", "account reset"])(
  "discards an edit after %s during local preparation",
  async (change) => {
    let finish!: (item: MistyImageAttachment) => void;
    vi.mocked(uploadMistyImage).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const { result, rerender } = open();
    const pending = result.current.edit(before, file);
    const canSave = vi.mocked(uploadMistyImage).mock.calls[0][1].canSave!;
    expect(canSave()).toBe(true);
    if (change === "thread switch") {
      rerender({ id: "other" });
      rerender({ id: "thread" });
    } else if (change === "account reset") {
      act(() => {
        resetMistyDraftAttachments("other");
        resetMistyDraftAttachments("me");
      });
    } else act(() => updateMistyDraftAttachments("me", "thread", () => [sibling]));
    expect(canSave()).toBe(false);
    finish(after);
    await expect(pending).rejects.toThrow("no longer in the open draft");
    expect(readMistyDraftAttachments("me", "thread")).not.toContain(after);
    expect(readMistyDraftAttachments("me", "other")).toHaveLength(0);
    if (change === "account reset") expect(deleteMistyImage).not.toHaveBeenCalled();
    else expect(deleteMistyImage).toHaveBeenCalledExactlyOnceWith(after);
  },
);
