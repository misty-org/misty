import { dispatchShortcutEvent } from "@/features/shortcuts";
import { useDevicePreferences } from "@/features/settings";
import type * as Settings from "@/features/settings";
import type * as MistyUi from "@misty/ui";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ArchivedThreadsSection } from "./ArchivedThreadsSection";
import { WorkbenchThreadsPage } from "./WorkbenchThreadsPage";

const host = vi.hoisted(() => ({
  request: vi.fn(),
  notice: vi.fn(),
  open: vi.fn(),
  account: "alice",
  profile: "work",
  space: "studio",
  personal: false,
  owner: "alice",
  disk: new Map<string, unknown>(),
}));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.request }));
vi.mock("@/features/spaces/components/space-row/use_window_space", () => ({
  useWindowSpace: () =>
    host.space
      ? {
          id: host.space,
          name: "Current Space",
          owner_user_id: host.owner,
          is_personal: host.personal,
        }
      : undefined,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: host.profile }),
  spaceWindow: () => ({ spaceId: host.space }),
  useProfileWindowStore: (pick: (state: { profile: { id: string } }) => unknown) =>
    pick({ profile: { id: host.profile } }),
}));
vi.mock("@/features/agents", () => ({
  agentThreadEvent: "fixture:threads",
  AgentAvatar: () => null,
  useAgentAccountId: () => host.account,
  useSpaceAgents: () => [],
  usePersonalAgentsStore: (pick: (state: unknown) => unknown) =>
    pick({
      accountId: host.account,
      agents: [
        { id: "bot", space_id: host.space, name: "Reviewer" },
        { id: "foreign", space_id: "invalid", name: "Secret name" },
      ],
    }),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof MistyUi>()),
  notify: host.notice,
}));
vi.mock("@/features/settings/open_settings", () => ({ openSettings: host.open }));
vi.mock("@/features/settings", async (original) => ({
  ...(await original<typeof Settings>()),
  readDeviceState: async (key: string) => ({ state: host.disk.get(key) ?? null }),
  mutateState: async (key: string, seed: () => unknown, reduce: (value: unknown) => unknown) => {
    const value = reduce(host.disk.get(key) ?? seed());
    host.disk.set(key, value);
    return value;
  },
}));
const stamp = "2026-12-15T06:00:00Z";
const base = "/spaces/studio/agent-threads";
const mutation = "/spaces/studio/conversations/channel%3A1/agent-threads/run%2F1/lifecycle";
const entry = {
  id: "run/1",
  conversation_id: "channel:1",
  agent_id: "bot",
  title: "Fix styles",
  group_name: "Launch",
  settled_at: stamp,
  last_activity_at: stamp,
};
function page(threads: unknown[], next?: string) {
  return { archive_supported: true, threads, next };
}
function organizer() {
  return <WorkbenchThreadsPage spaceId={host.space} />;
}
async function archiveAction() {
  fireEvent.keyDown(await screen.findByRole("button", { name: "Actions for Fix styles" }), {
    key: "Enter",
  });
  return screen.findByRole("menuitem", { name: "Archive thread" });
}
beforeEach(() => {
  host.request.mockReset();
  host.disk.clear();
  host.notice.mockReset().mockReturnValue({ dismiss: vi.fn() });
  host.account = host.owner = "alice";
  host.profile = "work";
  host.space = "studio";
  host.personal = false;
});
afterEach(cleanup);

it("archives only for this reader, leaves Settled intact and supports Undo", async () => {
  let archived = false;
  host.request.mockImplementation(async (url: string, init: RequestInit) => {
    if (url === base + "?archived=false") return page(archived ? [] : [entry]);
    if (url === mutation && init.method === "PATCH") {
      archived = JSON.parse(String(init.body)).archived;
      return { archived_at: archived ? stamp : null };
    }
    throw new Error("Unexpected request");
  });
  render(organizer());
  await screen.findByRole("region", { name: "Settled" });
  fireEvent.click(screen.getByRole("button", { name: "Archived threads" }));
  expect(host.open).toHaveBeenCalledWith("archived");
  fireEvent.click(await archiveAction());
  await waitFor(() => expect(screen.queryByText("Fix styles")).toBeNull());
  expect(host.request).toHaveBeenCalledWith(
    mutation,
    expect.objectContaining({ method: "PATCH", body: '{"archived":true}' }),
  );
  const undo = host.notice.mock.calls.at(-1)?.[0].action;
  expect(undo.label).toBe("Undo");
  act(() => undo.onSelect());
  await screen.findByRole("region", { name: "Settled" });
  expect(
    host.request.mock.calls.filter(([, init]) => init.method).map(([, init]) => init.body),
  ).toEqual(['{"archived":true}', '{"archived":false}']);
});
it.each([{ run_state: "approval" }, { lease_user_id: "bob" }, { queued: 1 }, { importing: true }])(
  "blocks active work %j without stopping it",
  async (fields) => {
    host.request.mockResolvedValue(page([{ ...entry, ...fields }]));
    render(organizer());
    expect((await archiveAction()).getAttribute("aria-disabled")).toBe("true");
    expect(host.request).toHaveBeenCalledOnce();
  },
);
it("searches across authorized pages, scopes agent names and restores without a message or new run", async () => {
  const older = { ...entry, archived_at: stamp };
  host.request
    .mockResolvedValueOnce(
      page(
        [
          { ...older, id: "other", title: "Ship beta", group_name: null, agent_id: "foreign" },
          { ...older, id: "restricted", title: "Do not show", space_id: "elsewhere" },
          entry,
        ],
        "next+older",
      ),
    )
    .mockResolvedValueOnce(page([older]))
    .mockResolvedValueOnce({ archived_at: null })
    .mockResolvedValueOnce(page([]));
  render(<ArchivedThreadsSection />);
  await screen.findByRole("button", { name: "Restore Fix styles" });
  expect(host.request.mock.calls.map(([url]) => url)).toEqual([
    base + "?archived=true",
    base + "?archived=true&before=next%2Bolder",
  ]);
  expect(screen.queryByText("Do not show")).toBeNull();
  expect(screen.queryByText("Secret name")).toBeNull();
  const search = screen.getByLabelText("Search archived threads");
  for (const value of ["reviewer", "LAUNCH", "styles"]) {
    fireEvent.change(search, { target: { value } });
    expect(screen.queryByText("Ship beta")).toBeNull();
    expect(screen.getByText("Fix styles")).toBeTruthy();
  }
  fireEvent.click(screen.getByRole("button", { name: "Restore Fix styles" }));
  await screen.findByText("No archived threads");
  expect(host.request.mock.calls.filter(([, init]) => init.method)).toEqual([
    [mutation, expect.objectContaining({ method: "PATCH", body: '{"archived":false}' })],
  ]);
});
it("rejects a legacy index and leaves the row available after a failed restore", async () => {
  host.request
    .mockResolvedValueOnce({ threads: [entry] })
    .mockResolvedValueOnce(page([{ ...entry, archived_at: stamp }]))
    .mockResolvedValueOnce({ settled_at: null });
  render(<ArchivedThreadsSection />);
  await screen.findByText("Update the Misty server to view archived threads.");
  expect(screen.queryByText("Fix styles")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  const button = await screen.findByRole("button", { name: "Restore Fix styles" });
  fireEvent.click(button);
  await waitFor(() =>
    expect(host.notice).toHaveBeenCalledWith(expect.objectContaining({ tone: "error" })),
  );
  expect((button as HTMLButtonElement).disabled).toBe(false);
});
it("aborts stale reads, clears searches and drops rows after losing access", async () => {
  let finish!: (value: unknown) => void;
  const old = new Promise((resolve) => {
    finish = resolve;
  });
  host.request
    .mockReturnValueOnce(old)
    .mockResolvedValueOnce(page([{ ...entry, archived_at: stamp }]))
    .mockRejectedValueOnce({ status: 403 });
  const view = render(<ArchivedThreadsSection />);
  const signal = host.request.mock.calls[0][1].signal;
  fireEvent.change(screen.getByLabelText("Search archived threads"), {
    target: { value: "private query" },
  });
  host.account = "other";
  view.rerender(<ArchivedThreadsSection />);
  expect(signal.aborted).toBe(true);
  await screen.findByText("Fix styles");
  await act(async () => finish(page([{ ...entry, title: "Old account", archived_at: stamp }])));
  expect(screen.queryByText("Old account")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Refresh archived threads" }));
  await waitFor(() => expect(screen.queryByText("Fix styles")).toBeNull());
});
it("uses only device references for Personal placement and excludes other profiles and accounts", async () => {
  host.personal = true;
  host.request.mockResolvedValue({ threads: [entry] });
  const view = render(organizer());
  fireEvent.click(await archiveAction());
  await waitFor(() => expect(screen.queryByText("Fix styles")).toBeNull());
  expect(host.request.mock.calls.map(([url]) => url)).toEqual([base]);
  expect(JSON.stringify([...host.disk.values()])).not.toContain("Fix styles");
  host.request.mockClear();
  view.rerender(<ArchivedThreadsSection />);
  await screen.findByText("Fix styles");
  host.profile = "other";
  view.rerender(<ArchivedThreadsSection />);
  await screen.findByText("No archived threads");
  host.account = "bob";
  host.profile = "work";
  view.rerender(<ArchivedThreadsSection />);
  expect(screen.getByText("Select a Space to view its archived threads")).toBeTruthy();
  host.account = "alice";
  view.rerender(<ArchivedThreadsSection />);
  fireEvent.click(await screen.findByRole("button", { name: /Restore Personal thread/ }));
  await screen.findByText("No archived threads");
  expect(host.request).not.toHaveBeenCalled();
});

it("rejects an unsupported server and never issues an archive write", async () => {
  host.request.mockResolvedValue({ threads: [entry] });
  render(organizer());
  expect((await archiveAction()).getAttribute("aria-disabled")).toBe("true");
  expect(host.request).toHaveBeenCalledOnce();
});
it("aborts a pending archive on a Space change and ignores a stale completion", async () => {
  let finish!: (value: unknown) => void;
  const pending = new Promise((resolve) => {
    finish = resolve;
  });
  host.request
    .mockResolvedValueOnce(page([entry]))
    .mockReturnValueOnce(pending)
    .mockResolvedValueOnce(page([]));
  const view = render(organizer());
  fireEvent.click(await archiveAction());
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(2));
  const signal = host.request.mock.calls[1][1].signal;
  host.space = "fresh";
  view.rerender(organizer());
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ archived_at: stamp }));
  expect(host.notice).not.toHaveBeenCalled();
  expect(screen.queryByText("Fix styles")).toBeNull();
  expect(host.request).toHaveBeenCalledTimes(3);
});

const idle = {
  ...entry,
  settled_at: null,
  last_activity_at: "2001-01-01T00:00:00Z",
  last_seq: 4,
  read_seq: 4,
  queued: 0,
  importing: false,
};
afterEach(() => useDevicePreferences.setState({ ready: false, state: null }));
it.each([
  { name: "Settled", action: "Reopen", extra: {} },
  {
    name: "Snoozed",
    action: "Unsnooze",
    extra: { last_outcome: "limited", limited_until: "2099-01-01T00:00:00Z" },
  },
])(
  "keeps automatic $name and its override local to the active account, profile and Space",
  async ({ name, action, extra }) => {
    useDevicePreferences.setState({
      ready: true,
      state: {
        version: 3,
        values: { "app.threads.auto_settle": true, "app.threads.limit_snooze": true },
      },
    });
    host.request.mockResolvedValue(page([{ ...idle, ...extra }]));
    const view = render(organizer());
    await screen.findByRole("region", { name });
    expect(host.disk.size).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Thread settings" }));
    expect(host.open).toHaveBeenCalledWith("threads");
    await archiveAction();
    fireEvent.click(screen.getByRole("menuitem", { name: action }));
    await screen.findByRole("region", { name: "Active" });
    expect(host.disk.size).toBe(1);
    expect(JSON.stringify([...host.disk])).not.toContain("Fix styles");
    host.profile = "elsewhere";
    view.rerender(organizer());
    await screen.findByRole("region", { name });
    host.profile = "work";
    view.rerender(organizer());
    await screen.findByRole("region", { name: "Active" });
    host.account = "bob";
    view.rerender(organizer());
    await screen.findByRole("region", { name });
    expect(host.request.mock.calls.some(([, init]) => init.method)).toBe(false);
  },
);
it("sends only the explicitly selected snooze through the lifecycle API", async () => {
  useDevicePreferences.setState({
    ready: true,
    state: {
      version: 3,
      values: { "app.threads.presets": JSON.stringify([{ kind: "after", minutes: 23 }]) },
    },
  });
  host.request
    .mockResolvedValueOnce(page([idle]))
    .mockResolvedValueOnce({ group_name: null, snoozed_until: "9999-12-31T23:59:59.000Z" })
    .mockResolvedValueOnce(page([{ ...idle, snoozed_until: "9999-12-31T23:59:59Z" }]));
  render(organizer());
  await archiveAction();
  const option = screen.getByRole("menuitem", { name: "Snooze 23 minutes" });
  expect(option.getAttribute("aria-description")).toBeTruthy();
  expect(option.textContent).toContain(option.getAttribute("aria-description"));
  expect(option.querySelector("kbd")).toBeNull();
  expect(screen.queryByRole("menuitem", { name: "Snooze 1 hour" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Snooze indefinitely" }));
  await screen.findByText("Snoozed indefinitely");
  expect(host.request.mock.calls.filter(([, init]) => init.method)).toEqual([
    [
      mutation,
      expect.objectContaining({
        method: "PATCH",
        body: JSON.stringify({ snoozed_until: "9999-12-31T23:59:59.000Z" }),
      }),
    ],
  ]);
});

vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => host.account,
}));
it.each([true, false])(
  "undo shortcut uses only an active, owned archive notice (live %s)",
  async (live) => {
    let archived = false;
    host.request.mockImplementation(async (url: string, init: RequestInit) => {
      if (url === base + "?archived=false") return page(archived ? [] : [entry]);
      if (url === mutation && init.method === "PATCH") {
        archived = JSON.parse(String(init.body)).archived;
        return { archived_at: archived ? stamp : null };
      }
      throw Error("unexpected");
    });
    const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
    window.addEventListener("keydown", dispatch, true);
    try {
      render(organizer());
      const main = screen.getByRole("main");
      main.getClientRects = () => [new DOMRect(0, 0, 400, 500)] as unknown as DOMRectList;
      fireEvent.click(await archiveAction());
      await waitFor(() => expect(screen.queryByText("Fix styles")).toBeNull());
      const target = screen.getByRole("button", { name: "Thread settings" });
      target.focus();
      const undo = (extra: KeyboardEventInit = {}) =>
        fireEvent.keyDown(target, {
          code: "KeyZ",
          key: "z",
          metaKey: true,
          altKey: true,
          ...extra,
        });
      expect(undo({ repeat: true })).toBe(true);
      expect(undo({ altKey: false })).toBe(true);
      host.account = "bob";
      expect(undo()).toBe(true);
      host.account = "alice";
      if (!live) host.notice.mock.calls.at(-1)?.[0].onDismiss();
      expect(archived).toBe(true);
      expect(undo()).toBe(!live);
      if (live) await waitFor(() => expect(archived).toBe(false));
      expect(undo()).toBe(true);
      expect(host.request.mock.calls.filter(([url]) => url === mutation)).toHaveLength(
        live ? 2 : 1,
      );
    } finally {
      window.removeEventListener("keydown", dispatch, true);
    }
  },
);
