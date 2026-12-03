import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useSpaceChatAiAdapter } from "./use_space_chat_ai_adapter";

const registered = vi.hoisted(() => ({ adapter: undefined as unknown }));

vi.mock("@/features/agents", () => ({
  useAiSurfaceAdapter: (adapter: unknown) => {
    registered.adapter = adapter;
  },
}));

type Adapter = {
  label: string;
  getContext: () => { id: string; title: string; href: string; revision: number }[];
  getSuggestedActions: () => { id: string }[];
  canApply: (artifact: unknown) => boolean;
  applyArtifact: (artifact: unknown) => Promise<void>;
};

afterEach(cleanup);

function adapterFor(options: Partial<Parameters<typeof useSpaceChatAiAdapter>[0]> = {}) {
  const draft = { text: "", setText: vi.fn(), setReplyToMessageId: vi.fn() };
  renderHook(() =>
    useSpaceChatAiAdapter({
      spaceId: "s",
      conversationId: "c",
      available: true,
      canWrite: true,
      title: "Design",
      messages: [{ id: "m1", seq: 7 } as SpaceMessage],
      draft,
      ...options,
    }),
  );
  return { adapter: registered.adapter as Adapter, draft };
}

const draftArtifact = (operations: Record<string, unknown>) => ({
  kind: "message_draft",
  operations,
});

describe("the Space chat's agent surface", () => {
  it("is absent where agents can't help", () => {
    adapterFor({ available: false });
    expect(registered.adapter).toBeNull();
  });

  it("describes the open conversation", () => {
    const { adapter } = adapterFor();
    expect(adapter.label).toBe("Design");
    expect(adapter.getContext()[0]).toMatchObject({ id: "c", title: "Design", revision: 7 });
    expect(adapter.getContext()[0].href).toContain("conversation=c");
    expect(adapter.getSuggestedActions().map((action) => action.id)).toContain("draft-message");
  });

  it("names the Space chat when no conversation is open", () => {
    const { adapter } = adapterFor({ conversationId: "", title: undefined, messages: [] });
    expect(adapter.label).toBe("Everyone chat");
    expect(adapter.getContext()[0]).toMatchObject({ id: "everyone", revision: 0 });
  });

  it("puts a draft for this chat into an empty composer", async () => {
    const { adapter, draft } = adapterFor();
    const artifact = draftArtifact({
      conversation_id: "c",
      text: "  Ship it  ",
      reply_to_message_id: "m1",
    });
    expect(adapter.canApply(artifact)).toBe(true);
    await adapter.applyArtifact(artifact);
    expect(draft.setText).toHaveBeenCalledWith("Ship it");
    expect(draft.setReplyToMessageId).toHaveBeenCalledWith("m1");
    await adapter.applyArtifact(draftArtifact({ conversation_id: "c", text: "Hi" }));
    expect(draft.setReplyToMessageId).toHaveBeenLastCalledWith("");
  });

  it("turns away drafts that don't fit", async () => {
    const { adapter } = adapterFor();
    expect(adapter.canApply({ kind: "note", operations: {} })).toBe(false);
    expect(adapter.canApply(draftArtifact({ conversation_id: "other", text: "Hi" }))).toBe(false);
    expect(adapter.canApply(draftArtifact({ conversation_id: "c", text: "  " }))).toBe(false);
    expect(
      adapter.canApply(draftArtifact({ conversation_id: "c", text: "x".repeat(20_001) })),
    ).toBe(false);
    expect(
      adapter.canApply(
        draftArtifact({ conversation_id: "c", text: "Hi", reply_to_message_id: "gone" }),
      ),
    ).toBe(false);
    await expect(
      adapter.applyArtifact(draftArtifact({ conversation_id: "other", text: "Hi" })),
    ).rejects.toThrow("regenerate");
    const busy = adapterFor({
      draft: { text: "typing", setText: vi.fn(), setReplyToMessageId: vi.fn() },
    });
    expect(busy.adapter.canApply(draftArtifact({ conversation_id: "c", text: "Hi" }))).toBe(false);
    const readOnly = adapterFor({ canWrite: false });
    expect(readOnly.adapter.canApply(draftArtifact({ conversation_id: "c", text: "Hi" }))).toBe(
      false,
    );
  });
});
