import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { WorkbenchAutomationsPage } from "./WorkbenchAutomationsPage";
import { HubWorkflowsPanel } from "./HubWorkflowsPanel";
import { scheduleRunInspection } from "./schedule_run_output";
import type { ScheduleAttempt } from "./hub_automation";

const host = vi.hoisted(() => ({
  history: vi.fn(),
  request: vi.fn(),
  open: vi.fn(),
  copy: vi.fn(),
  account: "owner",
  profile: "desktop",
  space: "team",
  generation: 1,
  device: { id: "mac", name: "Studio", remote_control: true, online: true },
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  currentProfile: () => ({ id: host.profile }),
  spaceWindow: () => ({ spaceId: host.space }),
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: host.account } }),
  useHostsStore: Object.assign(
    (read: (s: unknown) => unknown) => read({ devices: [host.device], loaded: true }),
    { getState: () => ({ load: async () => {} }) },
  ),
  activeHostOf: () => host.device,
  computerDevicesOf: () => [host.device],
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({ useSpacesStore: () => true }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: host.open }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.history }));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () => ({ data: [channel] }),
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ spaceRequest: host.request }) },
}));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/channel-threads/thread_api")),
  ...(await import("@/features/agents/channel-threads/thread_route")),
  ...(await import("@/features/agents/channel-threads/thread_moves")),
  ...(await import("@/features/agents/conversations/view/conversation_turns")),
}));

const channel = {
  id: "private:work",
  title: "Local",
  space_id: "team",
  kind: "agent",
  agent_id: "bot",
  audience: "single",
  permissions: ["messages.write"],
} as const;
const schedule = {
  id: "task",
  name: "Daily check",
  space_id: "team",
  channel_id: channel.id,
  created_by: "owner",
  target_device_id: "mac",
  message: "New request",
  schedule: "@daily",
  enabled: true,
  config_version: "d".repeat(64),
  last_error: "Other attempt error",
};
const run = {
  id: "auto_007",
  thread_id: "thread",
  channel_id: channel.id,
  attempted_at: "2026-12-16T08:00:00Z",
  automatic: true,
  status: "replied",
} as const;
const thread = {
  id: run.thread_id,
  space_id: channel.space_id,
  conversation_id: channel.id,
  maker_user_id: "owner",
  last_seq: 38,
  main: false,
  open: true,
};
const request = {
  thread_id: run.thread_id,
  id: "sent",
  client_nonce: run.id,
  seq: 21,
  kind: "person",
  sender_user_id: "owner",
  body: { v: 1, text: "Original request\n\nTrusted context envelope. Private metadata" },
};
const reply = {
  id: "reply",
  seq: 37,
  thread_id: run.thread_id,
  kind: "agent",
  sender_user_id: "owner",
  runner_user_id: "owner",
  reply_to: request.id,
  turn_nonce: "answer",
  body: {
    v: 2,
    done: true,
    message: {
      role: "assistant",
      content: 'Passed <a href=\'hidden\'>checks</a><!--misty-ledger:[{"requirement":"secret"}]-->',
      state: "completed",
      durationMs: 1100,
      model: "local-model",
      usage: { input: 1350, output: 44, costUsd: 0.0042 },
      reasoning: "Private reasoning",
    },
    items: [{ content: "Private tools" }],
  },
};
const other = {
  ...request,
  id: "later",
  client_nonce: "unrelated",
  seq: 38,
  body: { v: 1, text: "Other request" },
};
const index = "/spaces/team/conversations/private%3Awork/agent-threads";
const path = index + "/thread/messages?limit=50";
const history = "/spaces/team/schedules/task/runs";
const listHistory = history + "?limit=100";
const exactHistory = history + "?attempt=auto_007";
const button = (name: string) => screen.getByRole("button", { name });
const makeSource = (attempt: ScheduleAttempt = run) =>
  scheduleRunInspection(schedule, attempt, channel)!;
const read = () => makeSource().read(new AbortController().signal);
function prepare(messages: unknown[] = [other, reply, request]) {
  host.request.mockImplementation(async (url: string) => {
    if (url === index) return { threads: [thread] };
    if (url === path) return { messages };
    throw new Error("unexpected thread request");
  });
}
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(host, { account: "owner", profile: "desktop", space: "team", generation: 1 });
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: host.copy } });
  host.history.mockImplementation(async (url: string) => {
    if (url === "/spaces/team/schedules") return { schedules: [schedule] };
    if (url === listHistory || url === exactHistory) return { runs: [run] };
    throw new Error("unexpected schedule request");
  });
  prepare();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it("reads only the selected run on demand, presents its stored text and usage, and keeps rerun separate", async () => {
  render(<WorkbenchAutomationsPage spaceId="team" mode="runs" />);
  fireEvent.click(await screen.findByText("Agent replied"));
  expect(host.request).not.toHaveBeenCalled();
  fireEvent.click(button("Inspect output"));
  await screen.findByText("Original request");
  expect(screen.getByText(/Passed <a/).querySelector("a")).toBeNull();
  expect(screen.getByText(/different prompt/)).toBeTruthy();
  expect(
    screen.getByText(/local-model, 1.1 s, 1.4k input tokens, 44 output tokens, \$0.0042 estimated/),
  ).toBeTruthy();
  expect(document.body.textContent).not.toMatch(
    /Private metadata|Private tools|Private reasoning|Other request|secret|Other attempt error/,
  );
  expect(host.history).toHaveBeenLastCalledWith(
    exactHistory,
    expect.objectContaining({
      headers: { "If-Match": '"' + schedule.config_version + '"' },
      cache: "no-store",
      signal: expect.any(AbortSignal),
    }),
  );
  expect(host.request.mock.calls.map(([url]) => url)).toEqual([index, path]);
  for (const [, options] of host.request.mock.calls) {
    expect(options).toMatchObject({
      method: "GET",
      cache: "no-store",
      signal: expect.any(AbortSignal),
    });
  }
  expect(host.copy).not.toHaveBeenCalled();
  fireEvent.click(button("Copy run output"));
  await waitFor(() => expect(host.copy).toHaveBeenCalledWith("Passed <a href='hidden'>checks</a>"));
  fireEvent.click(button("Rerun"));
  expect(screen.getByText("New request")).toBeTruthy();
  expect(screen.getByText("Original request")).toBeTruthy();
  fireEvent.click(button("Cancel"));
  expect(host.history.mock.calls.every(([, opts]) => !opts?.method || opts.method === "GET")).toBe(
    true,
  );
  expect(host.open).not.toHaveBeenCalled();
  fireEvent.click(button("Hide output"));
  expect(screen.queryByText("Original request")).toBeNull();
});

it("can inspect an earlier failure from Schedules and retry the read without sending another request", async () => {
  prepare([
    {
      ...reply,
      seq: 38,
      body: {
        v: 1,
        done: true,
        message: {
          role: "assistant",
          state: "failed",
          content: "CLI exited",
          usage: { input: -1, costUsd: Infinity },
        },
      },
    },
    request,
  ]);
  host.request.mockRejectedValueOnce(new Error("sensitive details"));
  render(<WorkbenchAutomationsPage spaceId="team" />);
  fireEvent.click(await screen.findByText("Daily check"));
  fireEvent.click(button("Run history"));
  fireEvent.click(await screen.findByRole("button", { name: "Inspect output" }));
  await screen.findByText(/Couldn’t verify this run/);
  expect(screen.queryByText(/sensitive details/)).toBeNull();
  fireEvent.click(button("Retry reading output"));
  await screen.findByText("CLI exited");
  expect(screen.getByText("Agent reported an error")).toBeTruthy();
  expect(screen.queryByText(/input tokens|estimated/)).toBeNull();
  expect(host.request.mock.calls.map(([url]) => url)).toEqual([index, index, path]);
  act(() => {
    window.dispatchEvent(new Event(apiSessionInvalidEvent));
  });
  expect(screen.queryByText("CLI exited")).toBeNull();
});

it("aborts when hidden and clears the old snapshot on refresh failure", async () => {
  render(<WorkbenchAutomationsPage spaceId="team" mode="runs" />);
  fireEvent.click(await screen.findByText("Agent replied"));
  fireEvent.click(button("Inspect output"));
  await screen.findByText("Original request");
  host.history.mockRejectedValueOnce(new Error("stale revision"));
  fireEvent.click(button("Refresh output"));
  expect(screen.queryByText("Original request")).toBeNull();
  await screen.findByText(/Couldn’t verify this run/);
  const delayed = deferred<{ threads: unknown[] }>();
  host.request.mockReturnValueOnce(delayed.promise);
  fireEvent.click(button("Retry reading output"));
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(3));
  const signal = host.request.mock.calls.at(-1)![1].signal;
  fireEvent.click(button("Hide output"));
  expect(signal.aborted).toBe(true);
  await act(async () => delayed.resolve({ threads: [thread] }));
  expect(host.request).toHaveBeenCalledTimes(3);
  expect(screen.queryByText("Original request")).toBeNull();
});

it("supports paged histories with noncontiguous sequence IDs", async () => {
  const newer = Array.from({ length: 50 }, (_, i) => ({
    ...other,
    id: "other_" + i,
    seq: 100 - i,
  }));
  host.request
    .mockResolvedValueOnce({ threads: [{ ...thread, last_seq: 100 }] })
    .mockResolvedValueOnce({ messages: newer })
    .mockResolvedValueOnce({ messages: [request, reply] });
  expect((await read()).outputSnapshot?.content).toContain("Passed");
  expect(host.request.mock.calls[2]![0]).toBe(path + "&before=51");
});

it("keeps the saved prompt available while waiting and reads only recorded output after refresh", async () => {
  const pending = { ...run, status: "running" } as const;
  host.history.mockResolvedValueOnce({ runs: [pending] });
  host.request
    .mockResolvedValueOnce({ threads: [{ ...thread, last_seq: 21 }] })
    .mockResolvedValueOnce({ messages: [request] });
  const source = makeSource(pending);
  await expect(source.read(new AbortController().signal)).resolves.toMatchObject({
    state: "running",
    prompt: "Original request",
  });
  await expect(source.read(new AbortController().signal)).resolves.toMatchObject({
    state: "completed",
    outputSnapshot: { content: expect.stringContaining("Passed") },
  });
});

it("does not inspect unverified schedules, unqueued attempts, private paths or unrelated channels", () => {
  for (const status of ["unavailable", "removed", "blocked", "failed", "queued"] as const)
    expect(makeSource({ ...run, status })).toBeUndefined();
  for (const thread_id of ["", "..", "../another", "bad\\suffix"])
    expect(makeSource({ ...run, thread_id })).toBeUndefined();
  for (const candidate of [
    { kind: "text" as const },
    { audience: "space" as const },
    { readable: false },
    { project_member: false },
    { archived_at: "today" },
    { id: "other" },
    { space_id: "other" },
  ])
    expect(scheduleRunInspection(schedule, run, { ...channel, ...candidate })).toBeUndefined();
  expect(
    scheduleRunInspection({ ...schedule, config_version: undefined }, run, channel),
  ).toBeUndefined();
  expect(host.request).not.toHaveBeenCalled();
  expect(host.history).not.toHaveBeenCalled();
});

it.each(["account", "profile", "space", "generation"] as const)(
  "blocks a changed %s during the read",
  async (key) => {
    const source = makeSource();
    host.request.mockImplementationOnce(async () => {
      Object.assign(host, { [key]: key === "generation" ? 3 : "different" });
      return { threads: [thread] };
    });
    await expect(source.read(new AbortController().signal)).rejects.toThrow();
    expect(host.request).toHaveBeenCalledTimes(1);
  },
);

it("refuses reassigned attempts, mismatched thread metadata, and ambiguous matches", async () => {
  for (const invalid of [
    { id: "other" },
    { thread_id: "other" },
    { status: "removed" },
    { attempted_at: "later" },
    { automatic: false },
    { channel_id: "different" },
  ]) {
    host.history.mockResolvedValueOnce({ runs: [{ ...run, ...invalid }] });
    await expect(read()).rejects.toThrow();
  }
  expect(host.request).not.toHaveBeenCalled();
  for (const invalid of [
    { main: true },
    { imported: true },
    { maker_user_id: "guest" },
    { conversation_id: "another" },
    { space_id: "another" },
    { id: "wrong" },
  ]) {
    host.request.mockResolvedValueOnce({ threads: [{ ...thread, ...invalid }] });
    await expect(read()).rejects.toThrow();
  }
  expect(host.request.mock.calls.every(([url]) => url === index)).toBe(true);
});

it("rejects rewinds, duplicate replies, edited identities and unrelated text instead of guessing the result", async () => {
  for (const messages of [
    [other, request, { ...reply, reply_to: "unrelated" }],
    [other, request, { ...reply, runner_user_id: "guest" }],
    [
      other,
      request,
      { ...reply, body: { ...reply.body, message: { role: "tool", content: "secret" } } },
    ],
    [other, request, { ...reply, thread_id: "another" }],
    [other, { ...request, client_nonce: "not-scheduled" }, reply],
    [other, { ...request, sender_user_id: "visitor" }, reply],
    [other, request, reply, { ...reply, id: "duplicate", seq: 34 }],
    [other, request, reply, { ...request, id: "secondary", seq: 24 }],
    [other, request, reply, { ...request, id: "secondary" }],
    [other, request, reply, { ...other, id: "move", kind: "move", seq: 38, to_turn_nonce: "" }],
    [{ ...other, kind: "move", to_turn_nonce: "" }, request, reply],
  ]) {
    prepare(messages);
    await expect(read()).rejects.toThrow();
  }
});

function activeRun() {
  const running = { ...run, status: "running" };
  const canceled = { ...run, status: "canceled" };
  let current = running;
  host.history.mockImplementation(async (url: string) => {
    if (url === "/spaces/team/schedules") return { schedules: [schedule] };
    if (url === listHistory || url === exactHistory) return { runs: [current] };
    if (url === history + "/auto_007/cancel") return (current = canceled);
    throw new Error("Unexpected run action");
  });
}

it("confirms ending just this completion watch, leaving the agent, thread and schedule alone", async () => {
  activeRun();
  render(<WorkbenchAutomationsPage spaceId="team" mode="runs" />);
  fireEvent.click(await screen.findByText("Running"));
  fireEvent.click(button("Stop tracking"));
  expect(await screen.findByText(/agent can keep working/)).toBeTruthy();
  expect(host.history.mock.calls.every(([, opts]) => !opts.method)).toBe(true);
  fireEvent.click(button("Stop tracking run"));
  await screen.findByText("Tracking ended");
  expect(host.history.mock.calls.filter(([, opts]) => opts.method)).toEqual([
    [
      history + "/auto_007/cancel",
      { method: "POST", body: "{}", headers: { "If-Match": '"' + schedule.config_version + '"' } },
    ],
  ]);
  expect(host.request).not.toHaveBeenCalled();
  expect(host.open).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Stop tracking" })).toBeNull();
});

it("rechecks account generation at confirmation", async () => {
  activeRun();
  render(<WorkbenchAutomationsPage spaceId="team" mode="runs" />);
  fireEvent.click(await screen.findByText("Running"));
  fireEvent.click(button("Stop tracking"));
  const confirm = await screen.findByRole("button", { name: "Stop tracking run" });
  host.generation++;
  fireEvent.click(confirm);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(host.history.mock.calls.every(([, opts]) => !opts.method)).toBe(true);
});

it("lets a shared schedule owner end tracking from Workflows without private output or rerun access", async () => {
  activeRun();
  const shared = {
    ...channel,
    audience: "space" as const,
    permissions: ["messages.write" as const],
    created_by_user_id: "owner",
    created_at: run.attempted_at,
    updated_at: run.attempted_at,
    participants: [],
  };
  render(<HubWorkflowsPanel spaceId="team" channels={[shared]} />);
  fireEvent.click(button("Runs"));
  fireEvent.click(await screen.findByText("Running"));
  expect(screen.queryByRole("button", { name: "Inspect output" })).toBeNull();
  expect(button("Rerun").hasAttribute("disabled")).toBe(true);
  fireEvent.click(button("Stop tracking"));
  fireEvent.click(await screen.findByRole("button", { name: "Stop tracking run" }));
  await screen.findByText("Tracking ended");
  expect(host.request).not.toHaveBeenCalled();
  expect(
    host.history.mock.calls.filter(([, options]) => options.method).map(([url]) => url),
  ).toEqual([history + "/auto_007/cancel"]);
});

it("refuses confirmation when an active row has already settled on focus", async () => {
  let status = "running";
  host.history.mockImplementation(async (url: string) => {
    if (url === "/spaces/team/schedules") return { schedules: [schedule] };
    if (url === listHistory || url === exactHistory) return { runs: [{ ...run, status }] };
    throw new Error("unexpected request");
  });
  render(<WorkbenchAutomationsPage spaceId="team" mode="runs" />);
  fireEvent.click(await screen.findByText("Running"));
  fireEvent.click(button("Stop tracking"));
  const confirm = await screen.findByRole("button", { name: "Stop tracking run" });
  status = "replied";
  fireEvent.focus(window);
  await screen.findByText("Agent replied");
  fireEvent.click(confirm);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(host.history.mock.calls.every(([, opts]) => !opts.method)).toBe(true);
});

it.each(["schedules", "runs"] as const)(
  "pages older output from %s by exact attempt ID",
  async (mode) => {
    const next = listHistory + "&before=newer";
    host.history.mockImplementation(async (url: string) => {
      if (url === "/spaces/team/schedules") return { schedules: [schedule] };
      if (url === listHistory)
        return { runs: [{ ...run, id: "newer", status: "failed" }], before: "newer" };
      if (url === next || url === exactHistory) return { runs: [run] };
      throw new Error("Unexpected request");
    });
    render(<WorkbenchAutomationsPage spaceId="team" mode={mode} />);
    if (mode === "schedules") {
      fireEvent.click(await screen.findByText("Daily check"));
      fireEvent.click(button("Run history"));
    }
    fireEvent.click(await screen.findByText("Load older runs"));
    const older = await screen.findByText("Agent replied");
    if (mode === "runs") fireEvent.click(older);
    fireEvent.click(button("Inspect output"));
    await screen.findByText("Original request");
    expect(host.history.mock.calls.at(-1)?.[0]).toBe(exactHistory);
    expect(host.history.mock.calls.every(([, opts]) => !opts?.method)).toBe(true);
  },
);
