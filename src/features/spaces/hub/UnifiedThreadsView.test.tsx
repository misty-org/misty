import { automaticPlacement } from "./thread_placement";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as hubLive from "./hub_live";
import type { HubThreadRow } from "./hub_live";
import { UnifiedThreadsView, computeSnoozeUntil } from "./UnifiedThreadsView";

function makeThread(overrides: Partial<HubThreadRow> & { id: string }): HubThreadRow {
  return {
    conversation_id: "chan-1",
    agent_id: null,
    title: "Thread",
    lease_user_id: null,
    lease_device_id: null,
    run_sender_user_id: null,
    run_state: null,
    can_approve: false,
    last_outcome: null,
    last_outcome_at: null,
    last_outcome_by: null,
    last_activity_at: "2026-12-14T08:00:00Z",
    pinned_at: null,
    pin_order: null,
    settled_at: null,
    snoozed_until: null,
    group_name: null,
    ...overrides,
  };
}

const sampleThreads: HubThreadRow[] = [
  makeThread({
    id: "t-pinned",
    title: "Release checklist",
    pinned_at: "2026-12-14T07:00:00Z",
    group_name: "Launch",
  }),
  makeThread({
    id: "t-active",
    title: "Fix auth redirect",
    run_state: "approval",
  }),
  makeThread({
    id: "t-snoozed",
    title: "Follow up on billing",
    snoozed_until: "2099-01-01T09:00:00Z",
  }),
  makeThread({
    id: "t-settled",
    title: "Migrate SQLite schema",
    settled_at: "2026-12-13T18:00:00Z",
    group_name: "Infra",
  }),
];

describe("UnifiedThreadsView", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("groups threads into Pinned, Active, Snoozed, and Settled with group badges", () => {
    render(<UnifiedThreadsView spaceId="space-1" threads={sampleThreads} onOpenThread={vi.fn()} />);

    expect(screen.getByRole("region", { name: "Pinned" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Active" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Snoozed" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Settled" })).toBeTruthy();

    expect(screen.getByTestId("thread-group-badge-t-pinned").textContent).toContain("Launch");
    expect(screen.getByTestId("thread-group-badge-t-settled").textContent).toContain("Infra");
  });

  it("filters by search query and lifecycle bucket pills, and opens a thread on click", () => {
    const onOpenThread = vi.fn();
    render(
      <UnifiedThreadsView spaceId="space-1" threads={sampleThreads} onOpenThread={onOpenThread} />,
    );

    // Search by group name
    const search = screen.getByLabelText("Search threads");
    fireEvent.change(search, { target: { value: "Launch" } });
    expect(screen.getByText("Release checklist")).toBeTruthy();
    expect(screen.queryByText("Fix auth redirect")).toBeNull();

    // Clear search and filter by Settled pill
    fireEvent.change(search, { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Settled (1)" }));
    expect(screen.getByText("Migrate SQLite schema")).toBeTruthy();
    expect(screen.queryByText("Release checklist")).toBeNull();

    // Open thread
    fireEvent.click(screen.getByText("Migrate SQLite schema"));
    expect(onOpenThread).toHaveBeenCalledWith(expect.objectContaining({ id: "t-settled" }));
  });

  it("runs Pin, Snooze, Settle, and Group rename actions via setThreadLifecycle", async () => {
    const lifecycleSpy = vi.spyOn(hubLive, "setThreadLifecycle").mockResolvedValue({
      pinned_at: null,
      settled_at: null,
      snoozed_until: null,
      group_name: null,
    });
    const onReload = vi.fn();

    render(
      <UnifiedThreadsView
        spaceId="space-1"
        threads={sampleThreads}
        onOpenThread={vi.fn()}
        onReload={onReload}
      />,
    );

    // Open actions menu for the active thread and Pin it
    const activeMenuBtn = screen.getByRole("button", { name: "Actions for Fix auth redirect" });
    fireEvent.pointerDown(activeMenuBtn, { button: 0, ctrlKey: false });
    fireEvent.click(activeMenuBtn);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Pin" }));

    await waitFor(() => {
      expect(lifecycleSpy).toHaveBeenCalledWith("space-1", "chan-1", "t-active", { pinned: true });
    });

    // Open actions menu for settled thread and Reopen it
    const settledMenuBtn = screen.getByRole("button", {
      name: "Actions for Migrate SQLite schema",
    });
    fireEvent.pointerDown(settledMenuBtn, { button: 0, ctrlKey: false });
    fireEvent.click(settledMenuBtn);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Reopen" }));

    await waitFor(() => {
      expect(lifecycleSpy).toHaveBeenCalledWith("space-1", "chan-1", "t-settled", {
        settled: false,
      });
    });

    // Open actions menu for pinned thread and Rename group
    const pinnedMenuBtn = screen.getByRole("button", { name: "Actions for Release checklist" });
    fireEvent.pointerDown(pinnedMenuBtn, { button: 0, ctrlKey: false });
    fireEvent.click(pinnedMenuBtn);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rename group" }));

    const input = await screen.findByLabelText("Group name");
    fireEvent.change(input, { target: { value: "Q1 Release" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => {
      expect(lifecycleSpy).toHaveBeenCalledWith("space-1", "chan-1", "t-pinned", {
        group_name: "Q1 Release",
      });
    });
    expect(onReload).toHaveBeenCalled();
  });

  it("computes 1h, tomorrow, and next_week snooze timestamps", () => {
    const base = new Date("2026-12-14T10:00:00.000Z"); // Monday
    const oneHour = new Date(computeSnoozeUntil("1h", base));
    expect(oneHour.getTime() - base.getTime()).toBe(60 * 60 * 1000);

    const tomorrow = new Date(computeSnoozeUntil("tomorrow", base));
    expect(tomorrow.getTime()).toBeGreaterThan(base.getTime());

    const nextWeek = new Date(computeSnoozeUntil("next_week", base));
    expect(nextWeek.getDay()).toBe(1); // Monday
    expect(nextWeek.getTime()).toBeGreaterThan(base.getTime());
  });
});

describe("device-local automatic placement", () => {
  const now = Date.parse("2026-12-24T08:00:00Z");
  const options = { autoSettle: true, limitSnooze: true, days: 7 };
  const fresh = makeThread({ id: "one", last_seq: 7, read_seq: 7, importing: false, queued: 0 });
  it("only groups fully idle threads and respects unread, queued and active work", () => {
    expect(automaticPlacement(fresh, options, now)).toBe("settled");
    expect(automaticPlacement(fresh, { ...options, autoSettle: false }, now)).toBeUndefined();
    for (const guard of [
      { run_state: "input" as const },
      { run_state: "approval" as const },
      { lease_user_id: "person" },
      { lease_device_id: "host" },
      { active_turn_id: "turn" },
      { can_approve: true },
      { queued: 5 },
      { queued: undefined },
      { importing: true },
      { archived_at: "y" },
      { pinned_at: "y" },
      { read_seq: 6 },
      { read_seq: undefined },
      { settled_at: "y" },
      { snoozed_until: "2026-12-27T00:00:00Z" },
      { snoozed_until: "2026-12-23T00:00:00Z" },
      { last_activity_at: "bad" },
      { last_outcome_at: "2026-12-23T00:00:00Z" },
    ])
      expect(
        automaticPlacement({ ...fresh, ...guard }, options, now),
        JSON.stringify(guard),
      ).toBeUndefined();
  });
  it("wakes at the provider's reset, then uses the reset time to measure further inactivity", () => {
    const limited = {
      ...fresh,
      last_outcome: "limited" as const,
      limited_until: "2026-12-25T08:00:00Z",
    };
    expect(automaticPlacement(limited, options, now)).toBe("snoozed");
    expect(automaticPlacement(limited, { ...options, limitSnooze: false }, now)).toBeUndefined();
    expect(automaticPlacement(limited, options, Date.parse(limited.limited_until))).toBeUndefined();
    expect(automaticPlacement(limited, options, Date.parse("2027-01-01T08:00:00Z"))).toBe(
      "settled",
    );
  });
});
