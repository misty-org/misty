import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as nativeBridge from "@/shared/platform/native_invoke";
import { useDevicePreferences } from "@/features/settings";
import { UnifiedThreadsView } from "./UnifiedThreadsView";
import { indexThreadProjects, groupThreadsByProject } from "./thread_folders";
import { displayThreadState, observeThreadRuns, partitionThreadShelves } from "./thread_shelves";
import * as hub from "./hub_live";
import type { HubThreadRow } from "./hub_live";

function thread(id: string, fields: Partial<HubThreadRow> = {}): HubThreadRow {
  return {
    id,
    conversation_id: "local-channel",
    agent_id: null,
    title: id,
    lease_user_id: null,
    lease_device_id: null,
    run_sender_user_id: null,
    run_state: null,
    can_approve: false,
    last_outcome: null,
    last_outcome_at: null,
    last_outcome_by: null,
    last_activity_at: "2026-12-10T08:00:00Z",
    read_seq: 0,
    last_seq: 0,
    queued: 0,
    importing: false,
    ...fields,
  };
}
const moving = thread("In progress", { run_state: "working", lease_user_id: "alice" });
const later = "2099-01-01T09:00:00Z";
const earlier = "2026-12-09T08:00:00Z";
const options = { workingShelf: true, groupSections: true };
const setting = (working = true, grouping = true) =>
  useDevicePreferences.setState({
    ready: true,
    state: {
      version: 3,
      values: {
        "app.threads.working_shelf": working,
        "app.threads.group_sections": grouping,
      },
    },
  });
function page(rows: HubThreadRow[]) {
  return <UnifiedThreadsView spaceId="studio" threads={rows} onOpenThread={vi.fn()} />;
}
beforeEach(() => setting());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  useDevicePreferences.setState({ ready: false, state: null });
});
const region = (name: string) => within(screen.getByRole("region", { name }));
const search = (value: string) =>
  fireEvent.change(screen.getByLabelText("Search threads"), { target: { value } });

it("folds live runs, keeps labeled, parked and queued rows in place and shows requests first", () => {
  const rows = [
    thread("Other"),
    moving,
    thread("Input", { run_state: "input" }),
    thread("Group work", { group_name: "Inbox", run_state: "working" }),
    thread("Queued", { queued: 1 }),
    thread("Triage", { pinned_at: earlier, run_state: "working" }),
    thread("Snoozed task", { snoozed_until: later, run_state: "working" }),
    thread("Reviewed", { settled_at: earlier }),
  ];
  render(page(rows));
  expect(screen.queryByText("In progress")).toBeNull();
  fireEvent.click(region("Working").getByRole("button", { name: "Working 1" }));
  expect(region("Working").getByText("In progress")).toBeTruthy();
  for (const title of ["Other", "Input", "Group work", "Queued"])
    expect(region("Active").getByText(title)).toBeTruthy();
  expect(region("Pinned").getByText("Triage")).toBeTruthy();
  expect(region("Snoozed").getByText("Snoozed task")).toBeTruthy();
  expect(region("Settled").getByText("Reviewed")).toBeTruthy();
  expect(screen.getByRole("button", { name: "All (8)" })).toBeTruthy();
  act(() => setting(false, false));
  expect(screen.queryByRole("region", { name: "Working" })).toBeNull();
  expect(region("Active").getByText("In progress")).toBeTruthy();
  expect(screen.getByTestId("thread-group-badge-Group work")).toBeTruthy();
});
it("uses two seconds of exit grace across a continuation, then promotes the completed run without changing its status", () => {
  vi.useFakeTimers();
  const idle = thread("In progress", {
    last_outcome: "done",
    last_outcome_at: new Date().toISOString(),
  });
  const view = render(page([moving]));
  fireEvent.click(screen.getByRole("button", { name: "Working (1)" }));
  view.rerender(page([idle]));
  expect(region("Working").getByText("In progress")).toBeTruthy();
  expect(region("Working").queryByRole("img", { name: "Working" })).toBeNull();
  act(() => vi.advanceTimersByTime(1900));
  view.rerender(page([moving]));
  act(() => vi.advanceTimersByTime(400));
  expect(region("Working").getByText("In progress")).toBeTruthy();
  view.rerender(page([idle]));
  act(() => vi.advanceTimersByTime(2001));
  expect(screen.queryByRole("region", { name: "Working" })).toBeNull();
  expect(region("Active").getByText("In progress")).toBeTruthy();
  expect(screen.getByRole("button", { name: "All (1)" }).getAttribute("aria-pressed")).toBe("true");
});
it("returns approval/input, failed and stale exits immediately, even when a Working-only filter was active", () => {
  const now = Date.parse("2026-12-10T10:10:00Z");
  const before = observeThreadRuns([moving], new Map(), now);
  for (const fields of [
    { run_state: "approval" as const },
    { run_state: "input" as const },
    { last_outcome: "failed" as const },
    { last_outcome: "done" as const, last_outcome_at: earlier },
  ]) {
    const row = thread("In progress", fields);
    const { runs, nextDeadline } = observeThreadRuns([row], before.runs, now);
    const sections = partitionThreadShelves([row], options, runs, now, () => undefined);
    expect(sections.active).toEqual([row]);
    expect(nextDeadline).toBe(Infinity);
  }
  const view = render(page([moving]));
  fireEvent.click(screen.getByRole("button", { name: "Working (1)" }));
  view.rerender(page([thread("Other"), { ...moving, run_state: "approval" }]));
  expect(
    region("Active")
      .getAllByRole("button", { name: /Actions for/ })[0]
      .getAttribute("aria-label"),
  ).toBe("Actions for In progress");
});
it("keeps pinned groups together while snoozed and settled labels fold independently and search reveals them", () => {
  const group = { group_name: "Launch" };
  render(
    page([
      thread("QA", { ...group, pinned_at: earlier }),
      thread("Build", group),
      thread("Waiting", { ...group, run_state: "approval" }),
      thread("One", { ...group, snoozed_until: later }),
      thread("Two", { ...group, snoozed_until: later }),
      thread("Released", { ...group, settled_at: earlier }),
    ]),
  );
  const pinned = region("Pinned");
  expect(pinned.getByText("QA")).toBeTruthy();
  expect(pinned.getByText("Build")).toBeTruthy();
  expect(screen.queryByText("Released")).toBeNull();
  fireEvent.click(pinned.getByRole("button", { name: /Launch 3/ }));
  expect(pinned.getByRole("img", { name: "Waiting for you" })).toBeTruthy();
  expect(pinned.queryByText("Build")).toBeNull();
  fireEvent.click(region("Snoozed").getByRole("button", { name: /Launch 2/ }));
  expect(region("Snoozed").getByText("One")).toBeTruthy();
  expect(screen.getAllByText(/^Snoozed until/)).toHaveLength(1);
  expect(screen.queryByText("Released")).toBeNull();
  search("Build");
  expect(region("Pinned").getByText("Build")).toBeTruthy();
  search("Released");
  expect(region("Settled").getByText("Released")).toBeTruthy();
  search("");
  expect(screen.queryByText("Released")).toBeNull();
});
it("moves just one thread to an existing label or removes it through the existing personal lifecycle API", async () => {
  const apply = vi
    .spyOn(hub, "setThreadLifecycle")
    .mockResolvedValueOnce({ group_name: "Launch", settled_at: null, snoozed_until: null })
    .mockResolvedValueOnce({ group_name: null, settled_at: null, snoozed_until: null });
  render(page([thread("One", { group_name: "Launch" }), thread("Two")]));
  const choose = async (submenu: string, item: string) => {
    fireEvent.keyDown(screen.getByRole("button", { name: "Actions for Two" }), { key: "Enter" });
    fireEvent.keyDown(await screen.findByRole("menuitem", { name: submenu }), {
      key: "ArrowRight",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: item }));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  };
  await choose("Add to group", "Launch");
  expect(screen.getByRole("button", { name: "Launch 2" })).toBeTruthy();
  await choose("Move to group", "Remove from group");
  expect(screen.getByRole("button", { name: "Launch 1" })).toBeTruthy();
  expect(apply.mock.calls).toEqual([
    ["studio", "local-channel", "Two", { group_name: "Launch" }],
    ["studio", "local-channel", "Two", { group_name: null }],
  ]);
});
it("saves only opaque fold identifiers and scopes collapse to the account, profile and Space", async () => {
  let saved: unknown = null;
  const writes: unknown[] = [];
  vi.spyOn(nativeBridge, "invoke").mockImplementation(async (command, args) => {
    if (args?.scope !== "threads.organizer-folds.v1") throw new Error("Unexpected native setting");
    if (command === "settings_session_state") return { state: saved, revision: writes.length };
    if (command === "settings_session_commit") {
      saved = args.document;
      writes.push(saved);
      return;
    }
    throw new Error("No live device actions");
  });
  const scoped = (scopeKey: string) => (
    <UnifiedThreadsView
      scopeKey={scopeKey}
      spaceId="studio"
      threads={[thread("Private title", { group_name: "Private launch" })]}
      onOpenThread={vi.fn()}
    />
  );
  const view = render(scoped("profile A"));
  const heading = () => region("Active").getByRole("button", { name: /Private launch 1/ });
  fireEvent.click(heading());
  await waitFor(() => expect(writes).toHaveLength(1));
  expect(JSON.stringify(saved)).not.toMatch(/Private|profile/);
  expect(heading().getAttribute("aria-expanded")).toBe("false");
  view.rerender(scoped("profile B"));
  expect(screen.getByText("Private title")).toBeTruthy();
  view.rerender(scoped("profile A"));
  await waitFor(() => expect(heading().getAttribute("aria-expanded")).toBe("false"));
  search("Private title");
  expect(screen.getByText("Private title")).toBeTruthy();
  search("");
  await waitFor(() => expect(heading().getAttribute("aria-expanded")).toBe("false"));
  expect(writes).toHaveLength(1);
});

it("uses the most urgent real event for collapsed group marks", () => {
  const now = Date.parse("2026-12-10T08:30:00Z");
  const failed = thread("Failed", { last_outcome: "failed" });
  const limited = thread("Limited", { last_outcome: "limited", limited_until: later });
  expect(displayThreadState([moving, failed], now)).toEqual({ state: "failed" });
  expect(displayThreadState([moving, failed, limited], now)).toEqual({
    state: "waiting",
    stateLabel: "Usage limit reached",
  });
  expect(displayThreadState([limited, thread("Input", { run_state: "input" })], now)).toEqual({
    state: "waiting",
  });
  expect(displayThreadState([{ ...moving, last_outcome: "failed" }], now)).toEqual({
    state: "working",
  });
  expect(displayThreadState([{ ...limited, limited_until: earlier }], now)).toEqual({});
});

const channel = {
  id: "local-channel",
  space_id: "studio",
  kind: "agent" as const,
  readable: true,
  agent_id: "bot",
  title: "Release channel",
  project_id: "project",
  project_name: "Launch",
};
function assigned(id: string, patch: Partial<HubThreadRow> = {}) {
  return thread(id, { agent_id: "bot", space_id: "studio", ...patch });
}
it("files only real matches, retains unassigned rows and keeps same-named projects distinct", () => {
  const source = indexThreadProjects("studio", [
    channel,
    { ...channel, id: "another", project_id: "other" },
    { ...channel, id: "foreign", space_id: "other" },
    { ...channel, id: "blocked", project_member: false },
    { ...channel, id: "archived", archived_at: earlier },
    { ...channel, id: "hidden", readable: false },
  ]);
  for (const id of ["foreign", "blocked", "archived", "hidden"])
    expect(source(assigned("test", { conversation_id: id }))).toBeUndefined();
  expect(source(assigned("test", { agent_id: "other" }))).toBeUndefined();
  expect(source(assigned("test", { space_id: "elsewhere" }))).toBeUndefined();
  const result = groupThreadsByProject(
    [
      assigned("alpha"),
      assigned("beta", { conversation_id: "another" }),
      assigned("skip", { group_name: "Focus" }),
      thread("unknown"),
    ],
    { source, twoLines: false },
    true,
  );
  expect([...result.projects.keys()]).toEqual(["project", "other"]);
  expect(result.unfiled.map((thread) => thread.id)).toEqual(["skip", "unknown"]);
});
it("previews six rows, searches whole folders, keeps existing shelves, and toggles compact metadata", () => {
  const rows = [
    ...Array.from({ length: 8 }, (_, index) => assigned("Task " + index)),
    assigned("Pinned task", { pinned_at: earlier }),
    assigned("Manual task", { group_name: "Focus" }),
    assigned("Deferred task", { snoozed_until: later }),
    assigned("Settled task", { settled_at: earlier }),
    assigned("Outside", { conversation_id: "elsewhere" }),
  ];
  const source = indexThreadProjects("studio", [channel]);
  const open = vi.fn();
  const show = (twoLines: boolean) => (
    <UnifiedThreadsView
      spaceId="studio"
      folders={{ source, twoLines }}
      threads={rows}
      onOpenThread={open}
    />
  );
  const view = render(show(false));
  const folder = within(screen.getByRole("group", { name: "Launch" }));
  expect(folder.getByText("Task 5")).toBeTruthy();
  expect(folder.queryByText("Task 6")).toBeNull();
  expect(
    folder.getByText("Task 0").closest("[data-slot=thread-row]")?.hasAttribute("data-two-line"),
  ).toBe(false);
  expect(screen.getByRole("group", { name: "Focus" })).toBeTruthy();
  expect(region("Active").getByText("Outside")).toBeTruthy();
  expect(region("Pinned").getByText("Pinned task")).toBeTruthy();
  expect(region("Settled").getByText("Settled task")).toBeTruthy();
  expect(region("Snoozed").getByText("Deferred task")).toBeTruthy();
  fireEvent.click(folder.getByRole("button", { name: "Show 2 more" }));
  fireEvent.click(folder.getByRole("button", { name: "Task 7, Release channel" }));
  expect(open.mock.calls[0][0].id).toBe("Task 7");
  fireEvent.click(folder.getByRole("button", { name: "Show fewer" }));
  view.rerender(show(true));
  expect(
    folder.getByText("Task 0").closest("[data-slot=thread-row]")?.hasAttribute("data-two-line"),
  ).toBe(true);
  fireEvent.click(folder.getByRole("button", { name: "Launch 8" }));
  expect(screen.queryByText("Task 0")).toBeNull();
  search("Launch");
  expect(screen.getByText("Task 7")).toBeTruthy();
  expect(screen.queryByText("Outside")).toBeNull();
});
it("retains waiting requests beyond an otherwise collapsed preview", () => {
  const source = indexThreadProjects("studio", [channel]);
  const rows = [
    ...Array.from({ length: 8 }, (_, i) => assigned(String(i))),
    assigned("Waiting", { can_approve: true }),
  ];
  expect(
    groupThreadsByProject(rows, { source, twoLines: true }, true).projects.get("project")?.preview,
  ).toBe(9);
});
