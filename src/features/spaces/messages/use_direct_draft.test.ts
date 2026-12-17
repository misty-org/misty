import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { pruneDirectDrafts, useDirectDraft } from "./use_direct_draft";
import { resetDirectory } from "./social_directory";
import type { Direct } from "./social_api";

const env = vi.hoisted(() => ({ generation: 1 }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  readAPISessionGeneration: () => env.generation,
}));
const file = { id: "file", name: "budget.pdf", current_version: 3 };
const useDesignDraft = () => useDirectDraft("me", "design");
function send(draft: ReturnType<typeof useDirectDraft>) {
  let request: ReturnType<typeof draft.beginSend>;
  act(() => {
    request = draft.beginSend();
  });
  return request;
}
afterEach(() => {
  cleanup();
  pruneDirectDrafts();
  env.generation = 1;
});

it("keeps the intended file version across panes, prevents duplicate sends and drops a retry on edit", () => {
  const first = renderHook(useDesignDraft);
  act(() => {
    first.result.current.setAttachment(file);
  });
  const second = renderHook(useDesignDraft);
  expect(second.result.current.attachment).toEqual(file);
  const request = send(first.result.current);
  expect(request?.message.attachments).toEqual([{ artifact_id: "file", version: 3 }]);
  expect(second.result.current.sending).toBe(true);
  expect(second.result.current.beginSend()).toBeUndefined();
  act(() => {
    request?.finish(false);
  });
  expect(second.result.current.unsure?.client_nonce).toBe(request?.message.client_nonce);
  act(() => {
    second.result.current.setText("Updated");
  });
  expect(first.result.current.unsure).toBeUndefined();
  expect(first.result.current.text).toBe("Updated");
  act(() => {
    first.result.current.setAttachment(undefined);
  });
  expect(second.result.current.attachment).toBeUndefined();
});

it.each(["membership", "account", "session"])(
  "does not resurrect removed drafts after changes to %s",
  (change) => {
    const { result, rerender } = renderHook(useDesignDraft);
    act(() => {
      result.current.setText("Sensitive");
    });
    const request = send(result.current);
    expect(request).toBeTruthy();
    act(() => {
      if (change === "membership") pruneDirectDrafts([{ id: "support" } as Direct]);
      if (change === "account") resetDirectory("another-account");
      if (change === "session") env.generation++;
    });
    rerender();
    expect(request?.finish(false)).toBe(false);
    expect(result.current.text).toBe("");
    expect(result.current.unsure).toBeUndefined();
  },
);
