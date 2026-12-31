import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  session: 1000,
  uploadLibraryPath: vi.fn(),
  uploadLibraryBlob: vi.fn(),
  discardUnsentAttachment: vi.fn(async () => undefined),
}));
vi.mock("@/features/spaces/api/api", () => ({ spacesAPI: api }));
vi.mock("@/api/client/session", () => ({ readAPISessionGeneration: () => api.session }));

import { useSpaceChatDraft } from "./useSpaceChatDraft";

const artifact = (id: string) => ({
  id,
  name: id,
  mime: "text/plain",
  size: 1,
  current_version: 1,
});
const attachment = (id: string) => ({
  attachment: { id, upload_id: `up-${id}`, display_name: id },
});

afterEach(() => {
  cleanup();
  api.session++;
  vi.clearAllMocks();
});

it("adds each artifact once and no more than the message has room for", () => {
  const { result } = renderHook(() => useSpaceChatDraft("s", "c"));
  act(() => result.current.attachArtifacts([artifact("a"), artifact("b")]));
  act(() =>
    result.current.attachArtifacts([
      artifact("a"),
      artifact("c"),
      artifact("d"),
      artifact("e"),
      artifact("f"),
      artifact("g"),
      artifact("h"),
      artifact("i"),
      artifact("j"),
      artifact("k"),
    ]),
  );
  expect(result.current.selectedArtifacts.map((item) => item.id)).toEqual([
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
  ]);
  expect(result.current.attachmentSlotsLeft).toBe(0);
  expect(result.current.isEmpty).toBe(false);
  act(() => result.current.removeArtifact("c"));
  expect(result.current.attachmentSlotsLeft).toBe(1);
  act(() => result.current.reset());
  expect(result.current.isEmpty).toBe(true);
});

it("uploads dropped files into the conversation, only as many as fit", async () => {
  api.uploadLibraryBlob.mockImplementation(async (_space: string, file: File) =>
    attachment(file.name),
  );
  const { result } = renderHook(() => useSpaceChatDraft("s", "c"));
  act(() =>
    result.current.attachArtifacts(
      ["a", "b", "c", "d", "e", "f", "g", "h"].map((id) => artifact(id)),
    ),
  );
  const files = ["one", "two", "three"].map((name) => new File(["x"], name));
  await act(async () => {
    await result.current.attachFiles(files);
  });
  expect(api.uploadLibraryBlob).toHaveBeenCalledTimes(2);
  expect(api.uploadLibraryBlob).toHaveBeenCalledWith("s", files[0], "one", "attachment", {
    conversationId: "c",
  });
  expect(result.current.pendingAttachments.map((item) => item.id)).toEqual(["one", "two"]);
  expect(result.current.attachmentUploading).toBe(false);
  await act(async () => {
    await result.current.attachFiles([new File(["x"], "four")]);
  });
  expect(api.uploadLibraryBlob).toHaveBeenCalledTimes(2);
});

it("throws away what was uploaded when a later file fails, and keeps none of them", async () => {
  api.uploadLibraryPath
    .mockResolvedValueOnce(attachment("first"))
    .mockRejectedValueOnce(new Error("too big"));
  const { result } = renderHook(() => useSpaceChatDraft("s"));
  let failure: unknown;
  await act(async () => {
    await result.current.uploadAttachments(["/a", "/b"]).catch((error: unknown) => {
      failure = error;
    });
  });
  expect((failure as Error).message).toBe("too big");
  expect(api.uploadLibraryPath).toHaveBeenCalledWith("s", "/a", "attachment", {
    conversationId: undefined,
  });
  expect(api.discardUnsentAttachment).toHaveBeenCalledWith("s", "up-first");
  expect(result.current.pendingAttachments).toEqual([]);
  expect(result.current.attachmentUploading).toBe(false);
});

it("does nothing for an empty upload and forgets a removed attachment on the server", async () => {
  api.uploadLibraryPath.mockResolvedValue(attachment("kept"));
  const { result } = renderHook(() => useSpaceChatDraft("s", "c"));
  await act(async () => {
    await result.current.uploadAttachments([]);
  });
  expect(api.uploadLibraryPath).not.toHaveBeenCalled();
  await act(async () => {
    await result.current.uploadAttachments(["/kept"]);
  });
  const kept = result.current.pendingAttachments[0]!;
  act(() => result.current.removeAttachment(kept));
  expect(result.current.pendingAttachments).toEqual([]);
  expect(api.discardUnsentAttachment).toHaveBeenCalledWith("s", "up-kept");
});
