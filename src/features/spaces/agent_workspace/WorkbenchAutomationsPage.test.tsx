import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { WorkbenchAutomationsPage } from "./WorkbenchAutomationsPage";
const world = vi.hoisted(() => ({
  request: vi.fn(),
  open: vi.fn(),
  host: { id: "mac", name: "Studio", remote_control: true, online: true },
}));
vi.mock("./linked_thread", () => ({
  linkedOwner: () => ({ account: "me", spaceId: "space" }),
  currentLinkedOwner: () => true,
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "me" } }),
  useHostsStore: Object.assign(
    (read: (s: unknown) => unknown) => read({ devices: [world.host], loaded: true }),
    { getState: () => ({ load: async () => {} }) },
  ),
  activeHostOf: () => world.host,
  computerDevicesOf: () => [world.host],
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({ useSpacesStore: () => true }));
vi.mock("@/features/agents", () => ({
  agentThreadPath: (_: string, channel: string, thread: string) =>
    "/thread/" + channel + "/" + thread,
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: world.open }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: world.request }));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () => {
    const channel = {
      id: "private",
      kind: "agent",
      space_id: "space",
      agent_id: "bot",
      audience: "single",
      title: "Local",
      permissions: ["messages.write"],
    };
    return {
      data: [
        channel,
        { ...channel, id: "human", kind: "text" },
        { ...channel, id: "shared", audience: "space" },
        { ...channel, id: "other", space_id: "other" },
      ],
    };
  },
}));
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
const schedule = {
  name: "Daily review",
  space_id: "space",
  id: "task",
  channel_id: "private",
  created_by: "me",
  target_device_id: "mac",
  message: "Review",
  schedule: "@daily",
  enabled: true,
  config_version: "a".repeat(64),
};
it("never dispatches from listing, filters human, shared and unauthorized entries, and checks the reviewed version on explicit run", async () => {
  const hidden = ["human", "shared", "other"].map((channel_id) => ({
    ...schedule,
    id: channel_id,
    name: "Hidden",
    channel_id,
  }));
  const data = {
    schedules: [
      schedule,
      ...hidden,
      { ...schedule, id: "other-user", name: "Hidden", created_by: "you" },
    ],
  };
  world.request
    .mockResolvedValueOnce(data)
    .mockResolvedValueOnce({ thread_id: "new" })
    .mockResolvedValue(data);
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  expect(screen.queryByText("Hidden")).toBeNull();
  expect(world.request).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByText("Run now"));
  await waitFor(() => expect(world.open).toHaveBeenCalledWith("/thread/private/new", true));
  expect(world.request).toHaveBeenNthCalledWith(
    2,
    "/spaces/space/schedules/task/run",
    expect.objectContaining({
      method: "POST",
      headers: { "If-Match": '"' + schedule.config_version + '"' },
    }),
  );
});
it("uses the explicit schedule editor and paired computer for a new private schedule", async () => {
  world.request.mockResolvedValueOnce({ schedules: [] }).mockResolvedValueOnce(schedule);
  render(<WorkbenchAutomationsPage spaceId="space" />);
  await screen.findByText("No automations yet");
  fireEvent.click(screen.getByText("New Automation"));
  fireEvent.change(screen.getByLabelText("Schedule name"), { target: { value: "Check" } });
  fireEvent.change(screen.getByLabelText("Schedule message"), {
    target: { value: "Look at tests" },
  });
  fireEvent.click(screen.getByText("Create schedule"));
  await screen.findByText("Daily review");
  expect(JSON.parse(world.request.mock.calls[1]![1].body)).toMatchObject({
    name: "Check",
    channel_id: "private",
    target_device_id: "mac",
    message: "Look at tests",
  });
});
it("uses the paused version when editing rather than replaying the previous revision", async () => {
  const paused = { ...schedule, enabled: false, config_version: "b".repeat(64) };
  world.request
    .mockResolvedValueOnce({ schedules: [schedule] })
    .mockResolvedValueOnce(paused)
    .mockResolvedValueOnce({ ...paused, name: "Renamed review", config_version: "c".repeat(64) });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  fireEvent.click(screen.getByText("Pause"));
  await screen.findByText("Resume");
  const pause = world.request.mock.calls[1]![1];
  expect(JSON.parse(pause.body).enabled).toBe(false);
  expect(pause.headers["If-Match"]).toBe('"' + schedule.config_version + '"');
  fireEvent.click(screen.getByText("Edit"));
  fireEvent.change(screen.getByLabelText("Schedule name"), { target: { value: "Renamed review" } });
  fireEvent.click(screen.getByText("Save changes"));
  await screen.findByText("Renamed review");
  const edit = world.request.mock.calls[2]![1];
  expect(JSON.parse(edit.body)).toMatchObject({
    name: "Renamed review",
    enabled: false,
    target_device_id: "mac",
  });
  expect(edit.headers["If-Match"]).toBe('"' + paused.config_version + '"');
});
it("queues only the workflow step reviewed on this computer, with no human send", async () => {
  const run = {
    id: "run",
    channel_id: "private",
    space_id: "space",
    created_by: "me",
    target_device_id: "mac",
    workflow_name: "Check changes",
    started_at: "2026-12-15T00:00:00Z",
    status: "waiting_approval",
    pending_approval: { step_id: "s1", title: "Publish review", details: "Draft notes" },
    steps: [
      {
        id: "s1",
        message: "Draft notes",
        name: "Publish review",
        needs_review: true,
        status: "waiting_approval",
      },
    ],
  };
  world.request
    .mockResolvedValueOnce({ schedules: [] })
    .mockResolvedValueOnce({ runs: [run] })
    .mockResolvedValueOnce({ ...run, status: "queued", pending_approval: undefined });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  await screen.findByText("No automations yet");
  fireEvent.keyDown(screen.getAllByRole("button", { name: "Filters" })[0]!, { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Workflows" }));
  fireEvent.click(await screen.findByText("Approve step"));
  await screen.findByText("Prompts queued. Check the thread for results.");
  expect(world.request).toHaveBeenNthCalledWith(3, "/spaces/space/workflows/runs/run/approve", {
    method: "POST",
    body: JSON.stringify({ approved: true, step_id: "s1" }),
  });
  expect(world.request).toHaveBeenCalledTimes(3);
  expect(world.open).not.toHaveBeenCalled();
});

it("duplicates a schedule as an unsaved paused draft with its own time and reviewed destination", async () => {
  world.request.mockResolvedValueOnce({ schedules: [schedule] }).mockResolvedValueOnce({
    ...schedule,
    id: "new",
    name: "Copy of Daily review",
    enabled: false,
  });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  fireEvent.click(screen.getByText("Duplicate"));
  expect(world.request).toHaveBeenCalledTimes(1);
  fireEvent.change(screen.getByLabelText("Time in UTC"), { target: { value: "15:40" } });
  fireEvent.click(screen.getByText("Create schedule"));
  await screen.findByText("Copy of Daily review");
  expect(world.request).toHaveBeenCalledTimes(2);
  const [path, params] = world.request.mock.calls[1]!;
  expect(path).toBe("/spaces/space/schedules");
  expect(params.method).toBe("POST");
  expect(JSON.parse(params.body)).toEqual({
    name: "Copy of Daily review",
    enabled: false,
    schedule: "40 15 * * *",
    target_device_id: "mac",
    message: "Review",
    channel_id: "private",
  });
});

const attempt = {
  id: "auto_first",
  attempted_at: "2026-12-15T23:15:00Z",
  automatic: true,
  channel_id: "private",
  thread_id: "first",
  status: "replied",
};
it("loads schedule history on demand and opens only the original private thread", async () => {
  world.request.mockResolvedValueOnce({ schedules: [schedule] }).mockResolvedValueOnce({
    runs: [
      attempt,
      { ...attempt, id: "second", status: "failed", thread_id: undefined },
      { ...attempt, id: "third", status: "queued", automatic: false, thread_id: "third" },
    ],
  });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  expect(world.request).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByText("Run history"));
  const first = await screen.findByRole("button", {
    name: /Open thread for scheduled run .*Agent replied/,
  });
  expect(world.request).toHaveBeenNthCalledWith(
    2,
    "/spaces/space/schedules/task/runs?limit=100",
    expect.objectContaining({
      cache: "no-store",
      headers: { "If-Match": '"' + schedule.config_version + '"' },
    }),
  );
  expect(screen.getByText("Couldn’t queue")).toBeTruthy();
  expect(screen.getAllByRole("button", { name: /Open thread for/ })).toHaveLength(2);
  const third = screen.getByRole("button", { name: /Open thread for manual run .*Queued/ });
  first.focus();
  fireEvent.keyDown(first, { key: "ArrowDown", isComposing: true });
  expect(document.activeElement).toBe(first);
  fireEvent.keyDown(first, { key: "ArrowDown" });
  expect(document.activeElement).toBe(third);
  expect(world.open).not.toHaveBeenCalled();
  fireEvent.click(third);
  expect(world.open).toHaveBeenCalledWith("/thread/private/third", true);
  expect(world.request).toHaveBeenCalledTimes(2);
});

it("rejects unrelated threads, distinguishes a missing history service from no runs, and retries without dispatch", async () => {
  world.request
    .mockResolvedValueOnce({ schedules: [schedule] })
    .mockResolvedValueOnce({ runs: [attempt, { ...attempt, id: "other", channel_id: "human" }] })
    .mockRejectedValueOnce(new Error("Service unavailable"))
    .mockResolvedValueOnce({ runs: [] });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  fireEvent.click(screen.getByText("Run history"));
  await screen.findByText(/Run history is unavailable/);
  expect(screen.queryByText("Agent replied")).toBeNull();
  const retry = screen.getByRole("button", { name: "Refresh run history" });
  fireEvent.click(retry);
  await screen.findByText(/Run history is unavailable/);
  fireEvent.click(retry);
  await screen.findByText("No runs recorded yet.");
  expect(world.open).not.toHaveBeenCalled();
  expect(
    world.request.mock.calls.every(([, options]) => !options.method || options.method === "GET"),
  ).toBe(true);
});

it("cancels a pending history read on collapse and ignores late results after reopening", async () => {
  const delayed = deferred<{ runs: (typeof attempt)[] }>();
  world.request
    .mockResolvedValueOnce({ schedules: [schedule] })
    .mockReturnValueOnce(delayed.promise)
    .mockResolvedValueOnce({ runs: [] });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(await screen.findByText("Daily review"));
  const toggle = screen.getByText("Run history");
  fireEvent.click(toggle);
  const signal = world.request.mock.calls[1]![1].signal;
  fireEvent.click(toggle);
  expect(signal.aborted).toBe(true);
  fireEvent.click(toggle);
  await screen.findByText("No runs recorded yet.");
  delayed.resolve({ runs: [attempt] });
  await delayed.promise;
  expect(screen.queryByText("Agent replied")).toBeNull();
  expect(screen.getByText("No runs recorded yet.")).toBeTruthy();
});

it("shows private histories across schedules with scoped failures, recent first, and opens a selected thread", async () => {
  const data = {
    schedules: [
      schedule,
      { ...schedule, id: "other-schedule", name: "Another schedule" },
      { ...schedule, id: "missing", name: "Missing history" },
      { ...schedule, id: "other-person", created_by: "you" },
      { ...schedule, id: "other-space", space_id: "elsewhere" },
      ...["human", "shared", "other"].map((channel_id) => ({
        ...schedule,
        id: channel_id,
        channel_id,
      })),
    ],
  };
  world.request.mockImplementation(async (path: string) => {
    if (path === "/spaces/space/schedules") return data;
    if (path.endsWith("/task/runs?limit=100")) return { runs: [attempt] };
    if (path.endsWith("/other-schedule/runs?limit=100"))
      return {
        runs: [
          { ...attempt, status: "failed", automatic: false, attempted_at: "2026-12-16T04:05:00Z" },
        ],
      };
    return { runs: [{ ...attempt, channel_id: "human" }] };
  });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  await screen.findByText("Another schedule");
  expect(world.request).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByText("Runs"));
  await screen.findByText(/Couldn’t load run history for Missing history/);
  const rows = screen.getAllByRole("button", { name: /Agent replied|Couldn’t queue/ });
  expect(rows[0]?.textContent).toContain("Another schedule");
  expect(rows[1]?.textContent).toContain("Daily review");
  expect(world.request).toHaveBeenCalledTimes(5);
  expect(world.request.mock.calls.slice(2).map(([url]) => url)).toEqual(
    ["task", "other-schedule", "missing"].map(
      (id) => "/spaces/space/schedules/" + id + "/runs?limit=100",
    ),
  );
  fireEvent.click(rows[0]!);
  expect(screen.queryByText("Open thread")).toBeNull();
  const input = screen.getByLabelText("Search runs");
  fireEvent.change(input, { target: { value: "review scheduled studio" } });
  expect(screen.queryByText("Another schedule")).toBeNull();
  fireEvent.keyDown(input, { key: "Enter" });
  fireEvent.click(screen.getByText("Open thread"));
  expect(world.open).toHaveBeenCalledWith("/thread/private/first", true);
  expect(world.request.mock.calls.every(([, options]) => !options.method)).toBe(true);
});

it("reruns only the explicitly reviewed current version without resuming a paused schedule", async () => {
  const current = { ...schedule, enabled: false, message: "Inspect current state" };
  const post = deferred<{ thread_id: string }>();
  world.request.mockImplementation(async (path: string) => {
    if (path.endsWith("/task/runs?limit=100")) return { runs: [attempt] };
    if (path.endsWith("/task/run")) return post.promise;
    return { schedules: [current] };
  });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(screen.getByText("Runs"));
  fireEvent.click(await screen.findByText("Agent replied"));
  fireEvent.click(screen.getByText("Rerun"));
  expect(screen.getByText("Inspect current state")).toBeTruthy();
  expect(screen.getByText(/leaves the schedule paused/)).toBeTruthy();
  fireEvent.click(screen.getByText("Cancel"));
  expect(world.request.mock.calls.every(([, opts]) => !opts.method)).toBe(true);
  fireEvent.click(screen.getByText("Rerun"));
  fireEvent.click(screen.getByText("Run now"));
  expect(world.request.mock.calls.filter(([, opts]) => opts.method)).toEqual([
    [
      "/spaces/space/schedules/task/run",
      {
        method: "POST",
        body: "{}",
        headers: { "If-Match": '"' + schedule.config_version + '"' },
      },
    ],
  ]);
  expect((screen.getByRole("button", { name: "Rerun" }) as HTMLButtonElement).disabled).toBe(true);
  expect(world.open).not.toHaveBeenCalled();
  post.resolve({ thread_id: "second" });
  await waitFor(() => expect(world.open).toHaveBeenCalledWith("/thread/private/second", true));
});

it("edits a schedule from Runs and preserves its original cron spelling and the reviewed host", async () => {
  let current = { ...schedule, schedule: "0 0 * * *" };
  world.request.mockImplementation(async (path: string, options: RequestInit) => {
    if (path.endsWith("/task/runs?limit=100")) return { runs: [attempt] };
    if (options.method === "PATCH") {
      current = { ...current, name: "Nightly", config_version: "c".repeat(64) };
      return current;
    }
    return { schedules: [current] };
  });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(screen.getByText("Runs"));
  fireEvent.click(await screen.findByText("Agent replied"));
  fireEvent.click(screen.getByText("Edit schedule"));
  const save = screen.getByRole("button", { name: "Save changes" }) as HTMLButtonElement;
  expect(save.disabled).toBe(true);
  fireEvent.click(screen.getByRole("radio", { name: "Automations" }));
  fireEvent.change(screen.getByLabelText("Schedule name"), { target: { value: "Nightly" } });
  fireEvent.click(save);
  await screen.findByText("Nightly");
  const edits = world.request.mock.calls.filter(([, options]) => options.method);
  expect(edits).toHaveLength(1);
  expect(edits[0]![1].method).toBe("PATCH");
  expect(JSON.parse(edits[0]![1].body)).toMatchObject({
    name: "Nightly",
    schedule: "0 0 * * *",
    target_device_id: "mac",
    channel_id: "private",
  });
  expect(world.request.mock.calls.at(-1)?.[1].headers["If-Match"]).toBe(
    '"' + current.config_version + '"',
  );
  expect(world.open).not.toHaveBeenCalled();
});

it("withdraws a pending rerun confirmation when a schedule changes on another device", async () => {
  let current = schedule;
  world.request.mockImplementation(async (path: string) =>
    path.endsWith("/task/runs?limit=100") ? { runs: [attempt] } : { schedules: [current] },
  );
  render(<WorkbenchAutomationsPage spaceId="space" />);
  fireEvent.click(screen.getByText("Runs"));
  fireEvent.click(await screen.findByText("Agent replied"));
  fireEvent.click(screen.getByText("Rerun"));
  expect(screen.getByText("Run now")).toBeTruthy();
  current = { ...schedule, name: "Updated", config_version: "b".repeat(64) };
  fireEvent.focus(window);
  await screen.findByText("Updated");
  expect(screen.queryByText("Run now")).toBeNull();
  expect(world.request.mock.calls.every(([, options]) => !options.method)).toBe(true);
  expect(world.open).not.toHaveBeenCalled();
});

it("loads older approvals without moving the inspected run and drops older data after access loss", async () => {
  const base = {
    id: "run-2",
    channel_id: "private",
    space_id: "space",
    created_by: "me",
    target_device_id: "mac",
    workflow_name: "Recent review",
    started_at: "2026-12-14T00:00:00Z",
    status: "queued",
    steps: [{ id: "s2", message: "Current detail", name: "Summary", status: "queued" }],
  };
  const waiting = {
    ...base,
    id: "run-1",
    workflow_name: "Older review",
    started_at: "2026-12-12T00:00:00Z",
    status: "waiting_approval",
    pending_approval: { step_id: "s1", title: "Check docs", details: "Draft a plan" },
    steps: [
      {
        id: "s1",
        message: "Draft a plan",
        name: "Check docs",
        needs_review: true,
        status: "waiting_approval",
      },
    ],
  };
  const latest = {
    ...base,
    id: "run-3",
    workflow_name: "New run",
    started_at: "2026-12-15T00:00:00Z",
    steps: [],
  };
  world.request
    .mockResolvedValueOnce({ schedules: [] })
    .mockResolvedValueOnce({ runs: [base], before: base.id })
    .mockResolvedValueOnce({ runs: [latest, base], before: base.id })
    .mockResolvedValueOnce({ runs: [waiting] })
    .mockResolvedValueOnce({ runs: [latest, base] });
  render(<WorkbenchAutomationsPage spaceId="space" />);
  await screen.findByText("No automations yet");
  fireEvent.keyDown(screen.getAllByRole("button", { name: "Filters" })[0]!, { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Workflows" }));
  await screen.findByText("Current detail");
  fireEvent.click(await screen.findByText("Load older runs"));
  await screen.findByText("Older review");
  expect(screen.getByText("Current detail")).toBeTruthy();
  expect(world.request.mock.calls.at(-1)?.[0]).toBe("/spaces/space/workflows/runs?before=run-2");
  fireEvent.click(screen.getByText("Needs you (1)"));
  await screen.findByText("Draft a plan");
  fireEvent.focus(window);
  await screen.findByText("No approvals waiting.");
  expect(screen.queryByText("Draft a plan")).toBeNull();
  expect(screen.queryByText("Approve step")).toBeNull();
  expect(world.request.mock.calls.every(([, init]) => !init.method)).toBe(true);
});
