import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import type { HubThreadRow } from "./hub_live";
import { AgentItems, attentionItems } from "./AgentItems";

const host = vi.hoisted(() => ({ allowed: true, save: vi.fn(), patch: vi.fn() }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.patch }));
vi.mock("@/features/agents", () => ({
  saveAndShowLocalDraft: host.save,
  agentThreadEvent: "agent-thread",
}));
vi.mock("@/features/shortcuts", () => ({
  registerShortcutSurface: () => () => {},
  useShortcutLabel: () => "",
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("./linked_thread", () => ({ currentLinkedOwner: () => host.allowed }));
vi.mock("./LinkedThreadPreview", () => ({
  LinkedThreadPreview: ({ item }: { item: { note: ReactNode } }) => (
    <div>Private message{item.note}</div>
  ),
}));
const owner = { account: "one", profile: "profile", spaceId: "alpha", generation: 2 };
const row = (id: string, props: Partial<HubThreadRow> = {}): HubThreadRow => ({
  id,
  conversation_id: "agent",
  space_id: "alpha",
  agent_id: "agent",
  title: id,
  lease_user_id: null,
  lease_device_id: null,
  run_sender_user_id: null,
  run_state: null,
  can_approve: false,
  last_outcome: null,
  last_outcome_at: null,
  last_outcome_by: null,
  last_activity_at: "2026-10-01",
  ...props,
});
const name = () => "Codex";
beforeEach(() => {
  host.allowed = true;
  host.patch.mockReset();
  host.save.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);
it("leaves out foreign, archived, duplicate, resolved and human rows and gives live approvals priority", () => {
  const rows = [
    row("closed", { settled_at: "2026-10-01", last_outcome: "failed" }),
    row("human", { last_seq: 3, agent_id: null }),
    row("other", { space_id: "other", run_state: "input" }),
    row("archive", { archived_at: "2026-10-01", run_state: "approval" }),
    row("failed", { last_outcome: "failed" }),
    row("unread", { last_seq: 3 }),
    row("later", { snoozed_until: "2099-10-01", last_seq: 3 }),
    row("duplicate", { run_state: "input" }),
    row("duplicate", { last_seq: 3 }),
    row("question", { run_state: "input" }),
    row("approval", { can_approve: true }),
    row("active", { run_state: "working", last_outcome: "failed" }),
  ];
  expect(attentionItems(owner.spaceId, rows, name).map((item) => item.title)).toEqual([
    "approval",
    "question",
    "failed",
    "unread",
  ]);
});

it("saves only the typed draft on request and blocks stale ownership before validation and after switching accounts", async () => {
  const threads = [row("question", { run_state: "input" })];
  const tree = <AgentItems threads={threads} owner={owner} agentName={name} />;
  const pane = render(tree);
  fireEvent.click(screen.getByRole("button", { name: /Review agent items/ }));
  fireEvent.click(await screen.findByRole("button", { name: /question/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Draft a reply" }));
  fireEvent.change(screen.getByLabelText("Private reply draft"), {
    target: { value: "Review the result." },
  });
  expect(host.save).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Save local draft" }));
  await waitFor(() =>
    expect(host.save).toHaveBeenCalledExactlyOnceWith(
      owner,
      "Review the result.",
      expect.any(Function),
    ),
  );
  const validate = host.save.mock.calls[0]![2];
  expect(() => validate()).not.toThrow();
  host.allowed = false;
  pane.rerender(<AgentItems threads={threads} owner={owner} agentName={name} />);
  expect(screen.queryByText("Private message")).toBeNull();
  expect(() => validate()).toThrow("Item unavailable");
});

const loaded = (props: Partial<HubThreadRow>) =>
  row("Review", { last_seq: 17, read_seq: 3, ...props });
const lifecyclePath = "/spaces/alpha/conversations/agent/agent-threads/Review/lifecycle";
async function item(props: Partial<HubThreadRow> = {}) {
  const reload = vi.fn().mockResolvedValue(undefined);
  const tree = (data: Partial<HubThreadRow>) => (
    <AgentItems threads={[loaded(data)]} owner={owner} agentName={name} onReload={reload} />
  );
  const pane = render(tree(props));
  fireEvent.click(screen.getByRole("button", { name: /Review agent items/ }));
  const deferred = screen.queryByRole("button", { name: /Snoozed and resolved/ });
  if (deferred) fireEvent.click(deferred);
  fireEvent.click(await screen.findByText("Review"));
  await screen.findByText("Private message");
  return { reload, update: (data: Partial<HubThreadRow>) => pane.rerender(tree(data)) };
}

it("keeps approvals, live requests and queued work out of private triage", async () => {
  const active = { settled_at: "2027-10-01", snoozed_until: "2099-10-01" };
  const { update } = await item({ ...active, run_state: "approval" });
  for (const props of [
    { ...active, run_state: "input" as const },
    { ...active, can_approve: true },
    { lease_user_id: "viewer" },
    { queued: 1 },
    { importing: true },
    { run_state: "working" as const },
    { last_seq: undefined, last_outcome: "failed" as const },
  ]) {
    update(props);
    expect(screen.queryByRole("button", { name: "Resolve for me" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Snooze" })).toBeNull();
  }
  expect(host.patch).not.toHaveBeenCalled();
});

it("conditionally resolves only the reader's current revision and preserves new activity", async () => {
  const { reload } = await item();
  host.patch.mockResolvedValueOnce({ settled_at: "2026-12-16", snoozed_until: null });
  fireEvent.click(screen.getByRole("button", { name: "Resolve for me" }));
  await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));
  expect(host.patch).toHaveBeenCalledExactlyOnceWith(lifecyclePath, {
    method: "PATCH",
    body: JSON.stringify({ expected_last_seq: 17, settled: true }),
  });
  expect(attentionItems("alpha", [loaded({ settled_at: "2026-09-01" })], name)).toHaveLength(1);
  expect(host.save).not.toHaveBeenCalled();
});

it("snoozes on a reader's local morning and restores the previous list when the item wakes", async () => {
  const { reload, update } = await item();
  host.patch.mockImplementationOnce(async (_path: string, options: { body: string }) => ({
    settled_at: null,
    snoozed_until: JSON.parse(options.body).snoozed_until,
  }));
  fireEvent.keyDown(screen.getByRole("button", { name: "Snooze" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: /Tomorrow/ }));
  await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));
  const [path, options] = host.patch.mock.calls[0]!;
  const data = JSON.parse(options.body);
  expect(path).toBe(lifecyclePath);
  expect(data).toEqual({ expected_last_seq: 17, snoozed_until: expect.any(String) });
  const morning = new Date();
  morning.setDate(morning.getDate() + 1);
  morning.setHours(9, 0, 0, 0);
  expect(data.snoozed_until).toBe(morning.toISOString());
  update({ snoozed_until: data.snoozed_until });
  fireEvent.click(await screen.findByRole("button", { name: /Snoozed and resolved/ }));
  fireEvent.click(await screen.findByText("Review"));
  host.patch.mockResolvedValueOnce({ settled_at: null, snoozed_until: null });
  fireEvent.click(await screen.findByRole("button", { name: "Wake now" }));
  await waitFor(() => expect(reload).toHaveBeenCalledTimes(2));
  expect(JSON.parse(host.patch.mock.calls[1]![1].body)).toEqual({
    expected_last_seq: 17,
    clear_snooze: true,
  });
});

it("keeps a private draft and disables updates after the account changes", async () => {
  await item();
  fireEvent.click(screen.getByRole("button", { name: "Draft a reply" }));
  const input = screen.getByLabelText("Private reply draft");
  fireEvent.change(input, { target: { value: "unsubmitted" } });
  expect(screen.getByRole("button", { name: "Resolve for me" }).hasAttribute("disabled")).toBe(
    true,
  );
  fireEvent.change(input, { target: { value: "" } });
  host.allowed = false;
  fireEvent.click(screen.getByRole("button", { name: "Resolve for me" }));
  await waitFor(() => expect(screen.queryByText("Private message")).toBeNull());
  expect(host.patch).not.toHaveBeenCalled();
});

it("does not retry or drop the revision guard if the server rejects a reopen", async () => {
  await item({ settled_at: "2027-01-02" });
  host.patch.mockRejectedValueOnce(Error("stale"));
  fireEvent.click(screen.getByRole("button", { name: "Reopen for me" }));
  await screen.findByText(/Couldn’t update this item/);
  expect(host.patch).toHaveBeenCalledExactlyOnceWith(lifecyclePath, {
    method: "PATCH",
    body: JSON.stringify({ expected_last_seq: 17, settled: false }),
  });
});

it("binds resolve to the revision opened, even when the same item receives a message", async () => {
  const { update } = await item();
  const action = screen.getByRole("button", { name: "Resolve for me" });
  update({ last_seq: 18 });
  expect(screen.getByText(/New activity arrived/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Resolve for me" })).toBeNull();
  fireEvent.click(action);
  expect(host.patch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Back to items" }));
  fireEvent.click(await screen.findByText("Review"));
  host.patch.mockResolvedValueOnce({ settled_at: "2026-12-16", snoozed_until: null });
  fireEvent.click(await screen.findByRole("button", { name: "Resolve for me" }));
  await waitFor(() => expect(host.patch).toHaveBeenCalledTimes(1));
  expect(JSON.parse(host.patch.mock.calls[0]![1].body).expected_last_seq).toBe(18);
});
