import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { useSessionDraft } from "./use_session_draft";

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
