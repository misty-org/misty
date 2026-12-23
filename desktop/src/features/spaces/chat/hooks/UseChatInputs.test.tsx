import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatDraft } from "@/features/spaces/chat/composer/use_space_chat_draft";
import { useChatSuggestions } from "./use_chat_suggestions";
import { useComposerInput } from "./use_composer_input";
import { useJumpToMessage } from "./use_jump_to_message";
import { useMessageDeleteTarget } from "./use_message_delete_target";

afterEach(cleanup);

const members = [
  { user_id: "me", name: "Me", email: "me@x" },
  { user_id: "ana", name: "Ana", email: "ana@x" },
  { user_id: "bo", name: "Bo", email: "bo@y" },
] as SpaceMember[];

describe("mention suggestions", () => {
  it("lists others, roles and agents, narrowed by what was typed", () => {
    const { result } = renderHook(() =>
      useChatSuggestions({
        spaceId: "s",
        members,
        agents: [{ agent_id: "a1", agent_name: "Scout" }],
        roles: [{ id: "r1", name: "Mods", color: "#fff" }],
        currentUserId: "me",
      }),
    );
    expect(result.current.suggestions.map((s) => s.label)).toEqual(["Ana", "Bo", "Mods", "Scout"]);
    act(() => result.current.openAt("@x".slice(1)));
    expect(result.current.open).toBe(true);
    expect(result.current.suggestions.map((s) => s.label)).toEqual(["Ana"]);
    act(() => result.current.setActiveIndex(2));
    act(() => result.current.close());
    expect(result.current.open).toBe(false);
    expect(result.current.query).toBe("");
    act(() => result.current.openAt());
    expect(result.current.activeIndex).toBe(0);
  });
});

function draftWith(text: string, slots = 3) {
  const draft = {
    text,
    attachmentSlotsLeft: slots,
    setText: vi.fn((next: string | ((current: string) => string)) => {
      draft.text = typeof next === "function" ? next(draft.text) : next;
    }),
  };
  return draft;
}

function suggestionsState() {
  return { setOpen: vi.fn(), openAt: vi.fn(), close: vi.fn() };
}

describe("typing in the composer", () => {
  function input(
    text: string,
    extra: { canWrite?: boolean; canUpload?: boolean; slots?: number } = {},
  ) {
    const draft = draftWith(text, extra.slots);
    const suggestions = suggestionsState();
    const openPicker = vi.fn();
    const { result } = renderHook(() =>
      useComposerInput({
        draft: draft as unknown as SpaceChatDraft,
        suggestions: suggestions as never,
        canWriteMessages: extra.canWrite ?? true,
        canUploadAttachments: extra.canUpload ?? true,
        openPicker,
      }),
    );
    return { draft, suggestions, openPicker, result };
  }

  it("opens the file picker on @files", () => {
    const { result, draft, openPicker, suggestions } = input("");
    act(() => result.current.onChange("look @files"));
    expect(draft.text).toBe("look ");
    expect(suggestions.setOpen).toHaveBeenCalledWith(false);
    expect(openPicker).toHaveBeenCalledWith("files");
  });

  it("doesn't open the picker without room or permission", () => {
    const full = input("", { slots: 0 });
    act(() => full.result.current.onChange("@files"));
    expect(full.openPicker).not.toHaveBeenCalled();
    const noUpload = input("", { canUpload: false });
    act(() => noUpload.result.current.onChange("@files"));
    expect(noUpload.openPicker).not.toHaveBeenCalled();
  });

  it("suggests people after an @ and closes otherwise", () => {
    const { result, suggestions } = input("");
    act(() => result.current.onChange("hi @an"));
    expect(suggestions.openAt).toHaveBeenCalledWith("an");
    act(() => result.current.onChange("hi there"));
    expect(suggestions.close).toHaveBeenCalled();
  });

  it("ignores typing where the person can't write", () => {
    const { result, draft } = input("", { canWrite: false });
    act(() => result.current.onChange("hi"));
    expect(draft.setText).not.toHaveBeenCalled();
  });

  it("fills in a picked suggestion and starts a mention", () => {
    const { result, draft, suggestions } = input("hi @an");
    act(() => result.current.select({ kind: "member", id: "ana", label: "Ana" } as never));
    expect(draft.text).toBe("hi @Ana ");
    expect(suggestions.close).toHaveBeenCalled();
    act(() => result.current.beginMention());
    expect(draft.text).toBe("hi @Ana @");
    draft.text = "word";
    act(() => result.current.beginMention());
    expect(draft.text).toBe("word @");
    draft.text = "";
    act(() => result.current.beginMention());
    expect(draft.text).toBe("@");
    expect(suggestions.openAt).toHaveBeenCalledWith("");
  });
});

describe("jumping to a message", () => {
  function jump(props: Partial<Parameters<typeof useJumpToMessage>[0]>) {
    const loadOlder = vi.fn();
    const base = {
      spaceId: "s",
      conversationId: "c",
      linked: "",
      loaded: () => false,
      historyReady: true,
      history: "more",
      loadOlder,
    };
    const hook = renderHook(
      (next: Partial<Parameters<typeof useJumpToMessage>[0]>) =>
        useJumpToMessage({ ...base, ...props, ...next }),
      { initialProps: {} },
    );
    return { ...hook, loadOlder };
  }

  it("loads older pages until the linked message is there", () => {
    const { result, loadOlder, rerender } = jump({ linked: "m9" });
    expect(result.current.targetMessageId).toBe("m9");
    expect(loadOlder).toHaveBeenCalled();
    loadOlder.mockClear();
    rerender({ loaded: (id: string) => id === "m9" });
    expect(loadOlder).not.toHaveBeenCalled();
  });

  it("gives up on a jump once the whole history is in, and clears when it lands", () => {
    const { result, rerender } = jump({});
    act(() => result.current.setJumpTargetId("m3"));
    expect(result.current.targetMessageId).toBe("m3");
    rerender({ history: "complete" });
    expect(result.current.targetMessageId).toBe("");
    rerender({ history: "more" });
    act(() => result.current.setJumpTargetId("m4"));
    rerender({ history: "more", loaded: () => true });
    expect(result.current.targetMessageId).toBe("");
  });

  it("waits for history to be ready", () => {
    const { loadOlder } = jump({ linked: "m1", historyReady: false });
    expect(loadOlder).not.toHaveBeenCalled();
  });
});

describe("the message waiting to be deleted", () => {
  it("is forgotten when the chat changes", () => {
    const { result, rerender } = renderHook((key: string[]) => useMessageDeleteTarget(key), {
      initialProps: ["s", "c"],
    });
    const target = { id: "m" } as SpaceMessage;
    act(() => result.current.request(target));
    expect(result.current.message).toBe(target);
    rerender(["s", "other"]);
    expect(result.current.message).toBeNull();
    rerender(["s", "c"]);
    act(() => result.current.clear());
    expect(result.current.message).toBeNull();
  });
});
