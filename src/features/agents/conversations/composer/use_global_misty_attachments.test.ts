import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { readMistyDraftAttachments, resetMistyDraftAttachments } from "./draft_attachments";
import { useGlobalMistyAttachments } from "./use_global_misty_attachments";

const api = vi.hoisted(() => ({
  saveLocalAttachment: vi.fn(),
  deleteLocalAttachment: vi.fn(),
  dataUrl: vi.fn(),
}));
vi.mock("./local_attachments", () => api);
const report = vi.fn();
const file = (name: string) => new File([name], name, { type: "text/plain" });
function composer() {
  return renderHook(
    ({ id }) =>
      useGlobalMistyAttachments({
        sharedAccountId: "account",
        activeConversationId: id,
        newConversation: async () => id,
        onError: report,
      }),
    { initialProps: { id: "thread" } },
  );
}
beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal("URL", {
    createObjectURL: vi.fn(() => `blob:${crypto.randomUUID()}`),
    revokeObjectURL: vi.fn(),
  });
  resetMistyDraftAttachments("account");
});
afterEach(() => {
  cleanup();
  resetMistyDraftAttachments("");
  vi.unstubAllGlobals();
});

it("retries the original file in place after returning, while preventing duplicate or cross-thread retries", async () => {
  api.saveLocalAttachment.mockRejectedValueOnce(new Error("Disk unavailable"));
  const { result, rerender } = composer();
  await act(() => result.current.addFiles([file("a.txt"), file("b.txt")]));
  const [failed, ready] = result.current.attachments;
  expect(failed).toMatchObject({ error: "Disk unavailable", state: "failed" });
  expect(ready.state).toBe("ready");
  expect(result.current.consume()).toEqual([]);
  rerender({ id: "other" });
  await act(() => result.current.retry(failed));
  expect(api.saveLocalAttachment).toHaveBeenCalledTimes(2);
  rerender({ id: "thread" });
  await act(async () => {
    await Promise.all([result.current.retry(failed), result.current.retry(failed)]);
  });
  expect(api.saveLocalAttachment).toHaveBeenCalledTimes(3);
  expect(result.current.attachments[0]).toMatchObject({ name: "a.txt", state: "ready" });
  expect(result.current.attachments[1]).toBe(ready);
  expect(URL.revokeObjectURL).toHaveBeenCalledWith(failed.previewUrl);
  expect(report).toHaveBeenLastCalledWith("");
});

it("reserves a complete batch while preparing and skips a removed queued file", async () => {
  let finish!: () => void;
  const held = new Promise<void>((resolve) => {
    finish = resolve;
  });
  const first = file("a");
  const bytes = first.arrayBuffer();
  vi.spyOn(first, "arrayBuffer").mockImplementation(async () => {
    await held;
    return bytes;
  });
  const { result } = composer();
  let pending!: Promise<void>;
  act(() => {
    pending = result.current.addFiles([first, file("b"), file("c"), file("d")]);
  });
  expect(result.current.attachments).toHaveLength(4);
  await act(() => result.current.addFiles([file("extra")]));
  expect(report).toHaveBeenLastCalledWith("You can attach up to 4 files.");
  await act(() => result.current.remove(result.current.attachments[1]));
  await act(async () => {
    finish();
    await pending;
  });
  expect(result.current.attachments.map((item) => item.name)).toEqual(["a", "c", "d"]);
  expect(api.saveLocalAttachment).toHaveBeenCalledTimes(3);
});

it.each(["remove", "sign out"])("never saves after %s while reading the file", async (action) => {
  const { result } = composer();
  let pending!: Promise<void>;
  act(() => {
    pending = result.current.addFiles([file("private")]);
  });
  const first = result.current.attachments[0];
  await act(async () => {
    if (action === "remove") await result.current.remove(first);
    else {
      resetMistyDraftAttachments("other");
      resetMistyDraftAttachments("account");
    }
    await pending;
  });
  expect(api.saveLocalAttachment).not.toHaveBeenCalled();
  expect(URL.revokeObjectURL).toHaveBeenCalledWith(first.previewUrl);
  expect(readMistyDraftAttachments("account", "thread")).toEqual([]);
});

it("drops a completed local write if the user removed the item while saving", async () => {
  let finish!: () => void;
  const saving = new Promise<void>((resolve) => {
    finish = resolve;
  });
  let started!: () => void;
  const ready = new Promise<void>((resolve) => {
    started = resolve;
  });
  api.saveLocalAttachment.mockImplementationOnce(() => {
    started();
    return saving;
  });
  const { result } = composer();
  let pending!: Promise<void>;
  await act(async () => {
    pending = result.current.addFiles([file("notes.txt")]);
    await ready;
  });
  await act(async () => {
    await result.current.remove(result.current.attachments[0]);
    finish();
    await pending;
  });
  expect(api.deleteLocalAttachment).toHaveBeenCalledWith(
    expect.objectContaining({ name: "notes.txt", state: "ready" }),
  );
  expect(result.current.attachments).toEqual([]);
});
