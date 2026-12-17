import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiRequest, apiResponse } from "./request";
import { configureAPISession } from "./session";
import {
  beginRequestTrace,
  clearRequestTraces,
  followRequestTraces,
  requestTraceLimit,
  requestTraceSnapshot,
} from "./request_traces";
import { newClientRequestID } from "@/shared/platform/request_correlation";

vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: async () => "https://misty.invalid/api",
  resolveHostedAPIBase: () => "https://misty.invalid/api",
}));

const context: { account: string; profile: string; spaceId: string | null } = {
  account: "person-private",
  profile: "profile-private",
  spaceId: "space-private",
};
const session = {
  generation: 1,
  transitioning: false,
  signedOut: false,
  account: "person-private",
};
let observer: ReturnType<typeof followRequestTraces>;
const path =
  "/spaces/space-private/conversations/channel-private/agent-threads/thread-private/messages?query=private";
const start = () => beginRequestTrace(path, "GET", newClientRequestID());
beforeEach(() => {
  Object.assign(context, {
    spaceId: "space-private",
    account: "person-private",
    profile: "profile-private",
  });
  Object.assign(session, {
    generation: 1,
    transitioning: false,
    signedOut: false,
    account: context.account,
  });
  configureAPISession({
    isTransitioning: () => session.transitioning,
    isSignedOut: () => session.signedOut,
    readAccountId: () => session.account,
    readGeneration: () => session.generation,
    readToken: async () => "bearer-private",
  });
  observer = followRequestTraces(() => context);
});
afterEach(() => {
  observer.stop();
  vi.restoreAllMocks();
});

it("records one safe span for a deduplicated real API call with its actual generated ID", async () => {
  const fetch = vi
    .spyOn(globalThis, "fetch")
    .mockResolvedValue(
      new Response('{"body":"private"}', {
        headers: { "X-Request-ID": "server-private", "Set-Cookie": "private" },
      }),
    );
  const result = await Promise.all([apiRequest(path), apiRequest(path)]);
  expect(result).toEqual([{ body: "private" }, { body: "private" }]);
  expect(fetch).toHaveBeenCalledOnce();
  const headers = new Headers(fetch.mock.calls[0][1]?.headers);
  expect(headers.get("Authorization")).toContain("private");
  const rows = requestTraceSnapshot();
  expect(rows).toEqual([
    {
      name: "GET Agent threads",
      durationMs: expect.any(Number),
      endedAt: expect.any(Number),
      outcome: 200,
      traceId: headers.get("X-Request-ID"),
    },
  ]);
  expect(JSON.stringify(rows)).not.toContain("private");
});

it("separates HTTP failures, parse errors, network errors and cancellations without retaining bodies or errors", async () => {
  vi.spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(new Response('{"message":"server-private"}', { status: 403 }))
    .mockResolvedValueOnce(new Response("broken-private"))
    .mockRejectedValueOnce(new Error("network-private"))
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  await expect(apiRequest(path)).rejects.toMatchObject({ status: 403 });
  await expect(apiRequest(path)).rejects.toThrow();
  await expect(apiRequest(path, { method: "POST", body: "body-private" })).rejects.toThrow();
  await expect(apiRequest(path, { signal: AbortSignal.abort() })).rejects.toThrow();
  expect((await apiResponse(path)).status).toBe(204);
  const rows = requestTraceSnapshot();
  expect(rows.map((row) => row.outcome)).toEqual([
    204,
    "Canceled",
    "Network error",
    "Invalid response",
    403,
  ]);
  expect(JSON.stringify(rows)).not.toContain("private");
});

it("ignores foreign requests, auth endpoints, ambiguous paths and caller-provided request IDs", async () => {
  const externalId = newClientRequestID();
  const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async () => new Response("{}"));
  await apiRequest(path, { headers: { "X-Request-ID": externalId } });
  expect(new Headers(fetch.mock.calls[0][1]?.headers).get("X-Request-ID")).toBe(externalId);
  for (const other of [
    "/auth/token",
    "/spaces",
    "/agents",
    "/spaces/other/tasks",
    "/spaces/space-private/%2E%2E/other/tasks",
    "/spaces/space-private/../other",
  ]) {
    expect(beginRequestTrace(other, "GET", newClientRequestID())).toBeUndefined();
  }
  expect(beginRequestTrace(path, "SECRET", newClientRequestID())).toBeUndefined();
  expect(beginRequestTrace(path, "GET", "caller-private")).toBeUndefined();
  expect(requestTraceSnapshot()).toEqual([]);
  context.spaceId = null;
  observer.sync();
  expect(start()).toBeUndefined();
  beginRequestTrace("/agents/private", "GET", newClientRequestID())?.(200);
  expect(requestTraceSnapshot().map((row) => row.name)).toEqual(["GET Agents"]);
});

it("drops late completions on clear, Space/profile/account switch, sign-out and owner reset", () => {
  const clearAndReturn = () => {
    const old = start()!;
    start()!(204);
    expect(requestTraceSnapshot().length).toBe(1);
    return old;
  };
  let old = clearAndReturn();
  clearRequestTraces();
  old(400);
  expect(requestTraceSnapshot()).toEqual([]);
  for (const key of ["spaceId", "profile", "account"] as const) {
    const original = context[key]!;
    old = clearAndReturn();
    context[key] = "changed";
    observer.sync();
    context[key] = original;
    observer.sync();
    old(400);
    expect(requestTraceSnapshot()).toEqual([]);
  }
  old = clearAndReturn();
  session.generation++;
  old(400);
  expect(requestTraceSnapshot()).toEqual([]);
  session.signedOut = true;
  expect(start()).toBeUndefined();
  session.signedOut = false;
  const pending = start()!;
  observer.stop();
  pending(200);
  expect(requestTraceSnapshot()).toEqual([]);
});

it("bounds diagnostics to the latest requests and completes each span only once", () => {
  const finish = start()!;
  finish(401);
  finish(404);
  expect(requestTraceSnapshot().length).toBe(1);
  for (let i = 0; i < requestTraceLimit; i++) start()!(204);
  expect(requestTraceSnapshot()).toHaveLength(requestTraceLimit);
  expect(requestTraceSnapshot().every((row) => row.outcome === 204)).toBe(true);
});
