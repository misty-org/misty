import { describe, expect, it } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";
import { chatAccess } from "./use_space_chat_access";

const member = { id: "s", role: "member" } as Space;

describe("what a person may do in a chat", () => {
  it("follows the channel's own permissions over the Space's", () => {
    const access = chatAccess(member, { permissions: ["messages.read", "messages.react"] }, false);
    expect(access).toMatchObject({
      canWriteMessages: false,
      canUploadAttachments: false,
      canReact: true,
      canCreateThreads: false,
    });
  });

  it("writes without uploading where a channel denies uploads", () => {
    const access = chatAccess(
      member,
      { permissions: ["messages.read", "messages.write", "threads.create"] },
      false,
    );
    expect(access.canWriteMessages).toBe(true);
    expect(access.canUploadAttachments).toBe(false);
    expect(access.canCreateThreads).toBe(true);
  });

  it("falls back to the Space's permissions for the Space's own chat, and to nothing while read-only", () => {
    expect(chatAccess(member, undefined, false).canWriteMessages).toBe(true);
    expect(chatAccess(member, undefined, true).canReact).toBe(false);
  });
});
