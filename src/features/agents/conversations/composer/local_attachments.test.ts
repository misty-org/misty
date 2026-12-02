import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const disk = vi.hoisted(() => new Map<string, string>());
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    const key = `${args.account}/${args.kind}/${args.id}`;
    if (command === "agent_chats_swap") {
      disk.set(key, args.document as string);
      return true;
    }
    if (command === "agent_chats_get") return disk.get(key) ?? null;
    if (command === "agent_chats_delete") {
      disk.delete(key);
      return undefined;
    }
    return undefined;
  }),
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));

import { deleteMistyImage, uploadMistyImage } from "./misty_image_attachments";
import {
  localAttachmentFile,
  localAttachmentImage,
  localAttachmentsForRun,
} from "./local_attachments";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { useUserStore } from "@/features/account/core";

beforeEach(() => {
  disk.clear();
  useUserStore.setState({ accountId: "acct" });
  vi.stubGlobal(
    "URL",
    Object.assign(URL, { createObjectURL: () => "blob:preview", revokeObjectURL: vi.fn() }),
  );
});

afterEach(() => vi.unstubAllGlobals());

const file = (parts: string[], name: string, type: string) => new File(parts, name, { type });

describe("a file attached to a message", () => {
  it("keeps a text file on this computer and hands the run its text", async () => {
    const progress: number[] = [];
    const attached = await uploadMistyImage(
      file(["# Notes\nship it"], "notes.md", "text/markdown"),
      {
        onProgress: (value) => progress.push(value),
      },
    );
    expect(attached).toMatchObject({ name: "notes.md", mimeType: "text/markdown", state: "ready" });
    expect(progress).toEqual([0.5, 1]);
    const [forRun] = await localAttachmentsForRun(agentAccountId(), [attached.id, "missing"]);
    expect(forRun).toMatchObject({ id: attached.id, name: "notes.md", mime_type: "text/plain" });
    expect(forRun!.content_hash).toMatch(/^[0-9a-f]{64}$/);
    expect(await (await localAttachmentImage(attached.id)).text()).toBe("# Notes\nship it");
    const original = await localAttachmentFile(attached.id);
    expect(original.type).toBe("text/markdown");
  });

  it("keeps a PDF as it is", async () => {
    const attached = await uploadMistyImage(file(["%PDF-1.7"], "plan.pdf", "application/pdf"), {});
    const [forRun] = await localAttachmentsForRun(agentAccountId(), [attached.id]);
    expect(forRun!.mime_type).toBe("application/pdf");
  });

  it("refuses a file it can't send, one that's empty, and a document with no text", async () => {
    await expect(
      uploadMistyImage(file(["x"], "a.exe", "application/x-msdownload"), {}),
    ).rejects.toThrow("a.exe must be an image, PDF, Word document, or text file.");
    await expect(uploadMistyImage(file([], "e.txt", "text/plain"), {})).rejects.toThrow(
      "e.txt is empty.",
    );
    await expect(uploadMistyImage(file(["   "], "blank.txt", "text/plain"), {})).rejects.toThrow(
      "This document has no readable text.",
    );
  });

  it("forgets a removed attachment, and says so when it's asked for after", async () => {
    const attached = await uploadMistyImage(file(["hi"], "a.txt", "text/plain"), {});
    await deleteMistyImage({ ...attached, previewUrl: "blob:preview" });
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:preview");
    await expect(localAttachmentImage(attached.id)).rejects.toThrow("no longer on this computer");
    await expect(localAttachmentFile(attached.id)).rejects.toThrow("no longer on this computer");
  });

  it("leaves a draft attachment alone when it's removed", async () => {
    const attached = await uploadMistyImage(file(["hi"], "a.txt", "text/plain"), {});
    await deleteMistyImage({ ...attached, id: "draft-1", previewUrl: "https://x" });
    expect(await localAttachmentsForRun(agentAccountId(), [attached.id])).toHaveLength(1);
  });
});
