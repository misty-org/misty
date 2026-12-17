import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { startQueuedEditLease, type HoldRequest, type HoldResponse } from "./queued_edit_lease";

const held: HoldResponse = { status: "held" };
function setup() {
  const request = vi.fn<(payload: HoldRequest) => Promise<HoldResponse>>().mockResolvedValue(held);
  const status = vi.fn();
  const save = vi.fn().mockResolvedValue(undefined);
  const editor = { request, save, revision: "opaque/current" };
  const lease = startQueuedEditLease(editor, status);
  return {
    request,
    status,
    save,
    lease,
    actions: () => request.mock.calls.map(([body]) => body.action),
  };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
});

it("renews every 30 seconds, reacquires on expiry and releases only once", async () => {
  const { request, status, lease, actions } = setup();
  await vi.advanceTimersByTimeAsync(29999);
  expect(actions()).toEqual(["acquire"]);
  await vi.advanceTimersByTimeAsync(1);
  expect(actions()).toEqual(["acquire", "renew"]);
  request.mockResolvedValueOnce({ status: "expired" });
  await vi.advanceTimersByTimeAsync(30000);
  expect(actions()).toEqual(["acquire", "renew", "renew", "acquire"]);
  expect(status).toHaveBeenLastCalledWith("held");
  lease.end();
  lease.end();
  await vi.advanceTimersByTimeAsync(130000);
  expect(actions()).toEqual(["acquire", "renew", "renew", "acquire", "release"]);
  expect(new Set(request.mock.calls.map(([body]) => body.edit_id)).size).toBe(1);
  for (const [body] of request.mock.calls) expect(body.expected_revision).toBe("opaque/current");
});

it("serializes a release behind an unfinished acquire even after the dialog closes", async () => {
  const { request, status, lease, actions } = setup();
  const pending = deferred<HoldResponse>();
  request.mockReturnValueOnce(pending.promise);
  await vi.advanceTimersByTimeAsync(1);
  lease.end();
  expect(actions()).toEqual(["acquire"]);
  pending.resolve(held);
  await vi.advanceTimersByTimeAsync(30000);
  expect(actions()).toEqual(["acquire", "release"]);
  expect(status).not.toHaveBeenCalled();
});

it("waits for renewal before applying a draft and stops on a stale revision", async () => {
  const { request, status, lease, save, actions } = setup();
  await vi.advanceTimersByTimeAsync(1);
  const pending = deferred<HoldResponse>();
  request.mockReturnValueOnce(pending.promise);
  await vi.advanceTimersByTimeAsync(30000);
  const commit = lease.save("keep");
  pending.resolve({ status: "changed" });
  await expect(commit).rejects.toThrow();
  expect(save).not.toHaveBeenCalled();
  expect(status).toHaveBeenLastCalledWith("changed");
  lease.retry();
  await vi.advanceTimersByTimeAsync(130000);
  expect(actions()).toEqual(["acquire", "renew"]);
  lease.end();
});

it("requires reacquisition after sleep or failed renewal and never resubmits a write", async () => {
  const { request, save, lease, actions, status } = setup();
  await vi.advanceTimersByTimeAsync(1);
  vi.setSystemTime(Date.now() + 130000);
  await expect(lease.save("draft")).rejects.toThrow();
  await vi.advanceTimersByTimeAsync(0);
  expect(actions()).toEqual(["acquire", "acquire"]);
  request.mockRejectedValueOnce(Error("offline"));
  await vi.advanceTimersByTimeAsync(30000);
  expect(status).toHaveBeenLastCalledWith("offline");
  await expect(lease.save("draft")).rejects.toThrow();
  await vi.advanceTimersByTimeAsync(30000);
  expect(actions()).toEqual(["acquire", "acquire", "renew", "acquire"]);
  save.mockRejectedValueOnce(Error("timeout"));
  await expect(lease.save("draft")).rejects.toThrow(/confirm/);
  await vi.advanceTimersByTimeAsync(120000);
  expect(save).toHaveBeenCalledTimes(1);
  lease.end();
});

it("never allows a second submission or release to overtake an accepted save", async () => {
  const { lease, save, actions } = setup();
  await vi.advanceTimersByTimeAsync(0);
  const reply = deferred<void>();
  save.mockReturnValueOnce(reply.promise);
  const first = lease.save("hello");
  await expect(lease.save("again")).rejects.toThrow();
  lease.end();
  expect(actions()).toEqual(["acquire"]);
  reply.resolve();
  await first;
  await vi.advanceTimersByTimeAsync(0);
  expect(actions()).toEqual(["acquire", "release"]);
  expect(save).toHaveBeenCalledOnce();
});
