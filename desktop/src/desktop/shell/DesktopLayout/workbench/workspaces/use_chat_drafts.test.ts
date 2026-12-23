import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { useChatDrafts } from "./use_chat_drafts";
import { useSessionDraft } from "./use_session_draft";

it("shows the same unsent chats in Work and Editor, and starts only one", () => {
  const work = renderHook(() => useChatDrafts("shared", "claude"));
  const editor = renderHook(() => useChatDrafts("shared", "claude"));
  expect(editor.result.current.drafts).toHaveLength(1);
  act(() => editor.result.current.setPrompt("half a thought"));
  expect(work.result.current.current?.prompt).toBe("half a thought");
  work.unmount();
  editor.unmount();
  const again = renderHook(() => useChatDrafts("shared", "claude"));
  expect(again.result.current.drafts).toHaveLength(1);
  expect(again.result.current.current?.prompt).toBe("half a thought");
});

it("keeps what was written to a running chat while its block is hidden", () => {
  const shown = renderHook(() => useSessionDraft("me", "repo", "sess_1"));
  act(() => shown.result.current[1]("unsent"));
  shown.unmount();
  const back = renderHook(() => useSessionDraft("me", "repo", "sess_1"));
  expect(back.result.current[0]).toBe("unsent");
  const other = renderHook(() => useSessionDraft("me", "repo", "sess_2"));
  expect(other.result.current[0]).toBe("");
  act(() => back.result.current[1](""));
  expect(back.result.current[0]).toBe("");
});
