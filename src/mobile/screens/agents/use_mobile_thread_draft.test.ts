import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { threadAPI } from "@/features/agents";
import {
  loadMobileChannelThreads,
  loadMobileThread,
  useMobileAgentThreadsStore,
} from "./mobile_agent_threads";
import { useMobileThreadDraft } from "./use_mobile_thread_draft";

const scope = {
  me: "me",
  spaceId: "space",
  channelId: "channel",
  threadId: "thread",
  targetDeviceId: "host",
  canSend: true,
};
afterEach(() => {
  cleanup();
  useMobileAgentThreadsStore.getState().reset();
  vi.restoreAllMocks();
});

it("retains the mobile draft and delivery ID across a lost response and remount", async () => {
  const request = vi
    .spyOn(threadAPI, "send")
    .mockRejectedValueOnce(new Error("Lost response"))
    .mockResolvedValueOnce({ lease: false });
  const first = renderHook(() => useMobileThreadDraft(scope));
  act(() => first.result.current.setDraft("My prompt"));
  await act(async () => {
    await Promise.all([first.result.current.send(), first.result.current.send()]);
  });
  expect(request).toHaveBeenCalledTimes(1);
  first.unmount();
  const second = renderHook((props) => useMobileThreadDraft(props), {
    initialProps: { ...scope, me: "other" },
  });
  expect(second.result.current.draft).toBe("");
  second.rerender(scope);
  expect(second.result.current.draft).toBe("My prompt");
  await act(async () => second.result.current.send());
  const nonce = request.mock.calls[0]?.[3].client_nonce;
  expect(nonce).toMatch(/^msg_/);
  expect(request.mock.calls[1]?.[3]).toMatchObject({
    client_nonce: nonce,
    target_device_id: "host",
  });
  expect(second.result.current.draft).toBe("");
});

it("does not leak drafts or refill channel and thread data after signing out", async () => {
  vi.spyOn(threadAPI, "list").mockResolvedValue({ threads: [] });
  vi.spyOn(threadAPI, "messages").mockResolvedValue({ messages: [] });
  vi.spyOn(threadAPI, "queue").mockResolvedValue({ entries: [] });
  vi.spyOn(threadAPI, "send").mockRejectedValueOnce(new Error("Lost response"));
  const { result } = renderHook(() => useMobileThreadDraft(scope));
  act(() => result.current.setDraft("Original"));
  const lateEdit = result.current.setDraft;
  await act(async () => {
    const inFlight = [
      loadMobileChannelThreads(scope.spaceId, scope.channelId),
      loadMobileThread(scope.spaceId, scope.channelId, scope.threadId),
      result.current.send(),
    ];
    useMobileAgentThreadsStore.getState().reset();
    lateEdit("From the previous account");
    await Promise.all(inFlight);
  });
  expect(useMobileAgentThreadsStore.getState()).toMatchObject({
    drafts: {},
    threads: {},
    channels: {},
  });
  expect(result.current.draft).toBe("");
});
