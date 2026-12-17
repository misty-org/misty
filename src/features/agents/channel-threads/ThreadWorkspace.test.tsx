// T3 Code useThreadActionMenu.test.ts and ThreadWorkspaceService.ts,
// 3230a8a3. Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { AgentProfile } from "@/shared/schemas";
import { usePrivateThreadActions } from "./PrivateThreadActions";
import { reviewThreadWorkspace } from "./thread_workspace";
import type { AgentThreadRow } from "./thread_types";

const place = {
  spaceId: "personal",
  channelId: "channel",
  threadId: "main",
  agentId: "agent",
  projectId: "",
};
const agent = {
  id: "agent",
  name: "Ada",
  space_id: "personal",
  owner_user_id: "me",
  enabled: true,
  engine: "codex",
} as AgentProfile;
const owner = {
  account: "me",
  profile: "profile",
  windowId: "window",
  spaceId: "personal",
  channelId: "channel",
  threadId: "main",
  agentId: "agent",
  deviceId: "dev_here",
  lastSeq: 9,
  sessionVersion: 3,
};
const source: AgentThreadRow = {
  id: "main",
  space_id: "personal",
  conversation_id: "channel",
  maker_user_id: "me",
  members: [],
  main: true,
  last_seq: 9,
  read_seq: 9,
  session_version: 3,
  queued: 0,
  open: true,
  title: null,
  title_by: null,
  updated_at: "2026-12-03",
  created_at: "2026-12-01",
  lease_user_id: null,
};
const project = {
  id: "p",
  space_id: "personal",
  name: "App",
  revision: 2,
  owner_user_id: "me",
  role: "admin",
};
const original = { revision: "initial", target: { kind: "scratch" } };
const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  open: vi.fn(),
  load: vi.fn(),
  pick: vi.fn(),
  list: vi.fn(),
  refresh: vi.fn(),
  projects: vi.fn(),
  link: vi.fn(),
  notice: vi.fn(),
  row: {} as AgentThreadRow,
  profile: "profile",
  windowId: "window",
  account: "me",
  personal: true,
  referenceOnly: false,
  spaceOwner: "me",
  picked: "dev_here",
  header: "dev_here",
  active: true,
  live: {},
  queue: [] as unknown[],
  pending: [] as unknown[],
  switchSpace: () => {},
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: env.notice }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spaceProjects: env.projects,
  spacesGateway: {
    get: () => ({
      store: {
        getState: () => ({
          snapshotReady: true,
          referenceOnly: env.referenceOnly,
          spaces: [{ id: "personal", is_personal: env.personal, owner_user_id: env.spaceOwner }],
        }),
      },
      personalProjectFolder: env.link,
    }),
  },
}));
vi.mock("@/features/agents/context-panel/editor/FavoriteEditor", () => ({
  useFavoriteEditor: () => ({}),
}));
vi.mock("@/features/agents/context-panel/panes/panel_thread", () => ({
  panelIdentity: () => "session",
  panelThread: () => (env.active ? env.row : undefined),
}));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["codex"],
  ENGINE_NAMES: { codex: "Codex" },
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: vi.fn(),
  useShortcutLabel: () => "",
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.windowId,
  useWorkspaceViewShown: () => env.active,
  onSpaceWindowSwitch: (fn: () => void) => {
    env.switchSpace = fn;
    return () => {
      env.switchSpace = () => {};
    };
  },
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": env.header }),
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ accountId: env.account, agents: [agent] }) },
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: env.open }));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/settings", () => ({
  readDeviceState: vi.fn(async () => ({ state: null })),
}));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: env.pick }));
vi.mock("@/features/agents/engines/engines_api", () => ({ listEngines: vi.fn() }));
vi.mock("@/features/agents/conversations/ask/local_agent_draft", () => ({
  verifyLocalAgentTarget: env.refresh,
}));
vi.mock("./private_file_run", () => ({ runPrivateTurn: vi.fn() }));
vi.mock("./channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({
      localDeviceId: "dev_here",
      pickedByChannel: { channel: env.picked },
      byChannel: {},
    }),
  },
}));
vi.mock("./thread_store", () => ({
  loadChannel: env.load,
  useThreadStore: {
    getState: () => ({
      threads: {
        main: { place, loaded: true, pending: env.pending, live: env.live, queue: env.queue },
      },
    }),
  },
}));
vi.mock("./thread_api", () => ({ threadAPI: { list: env.list } }));

function View({ device = "dev_here" }: { device?: string }) {
  const root = useRef<HTMLDivElement>(null);
  const { actions, dialog } = usePrivateThreadActions({
    account: "me",
    place,
    agent,
    project: "",
    root,
    enabled: true,
    workspaceDevice: device,
    workspaceIdle: true,
  });
  return (
    <div ref={root}>
      <textarea aria-label="Existing draft" defaultValue="Keep my draft" />
      {actions.map((action) => (
        <button key={action.id} disabled={action.disabled} onClick={action.onSelect}>
          {action.label}
        </button>
      ))}
      {dialog}
    </div>
  );
}
const action = "Move thread to folder";
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const writes = () => env.invoke.mock.calls.filter(([name]) => name === "thread_workspace_move");
const open = () => {
  const view = render(<View />);
  click(action);
  return view;
};
const select = async (name: RegExp) => fireEvent.click(await screen.findByRole("radio", { name }));
const request = async () => {
  const { signal } = new AbortController();
  const review = await reviewThreadWorkspace(
    { place, agent, account: "me", current: () => env.row },
    "dev_here",
  )(signal);
  return { review, signal };
};
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(env, {
    account: "me",
    profile: "profile",
    windowId: "window",
    active: true,
    personal: true,
    referenceOnly: false,
    spaceOwner: "me",
    picked: "dev_here",
    header: "dev_here",
    live: {},
    pending: [],
    queue: [],
    row: { ...source },
  });
  env.list.mockResolvedValue({ threads: [source] });
  env.refresh.mockResolvedValue({ agent, channel: { project_id: null }, ctx: { guard: vi.fn() } });
  env.projects.mockResolvedValue({ projects: [project] });
  env.link.mockReturnValue({ folder: "/projects/app", generation: 1 });
  env.pick.mockResolvedValue(["/docs"]);
  env.invoke.mockImplementation(async (name, args) => {
    if (name === "thread_workspace_read") return original;
    if (name === "thread_workspace_promote") return "p";
    if (name === "thread_workspace_move") return { revision: "next", target: args.target };
    if (name === "host_git_info") return null;
    throw Error("Unexpected command");
  });
});
afterEach(cleanup);

it("moves the same projectless main thread only after explicit live project review, preserving the draft", async () => {
  open();
  await select(/App/);
  expect(writes()).toHaveLength(0);
  expect(screen.queryByRole("radio", { name: "Thread folder" })).toBeNull();
  expect(env.link).toHaveBeenCalledWith(
    { account: "me", profile: "profile", spaceId: "personal" },
    "p",
  );
  click("Move thread");
  await waitFor(() => expect(env.notice).toHaveBeenCalled());
  expect(writes()).toEqual([
    [
      "thread_workspace_move",
      {
        owner,
        expected: original,
        target: { kind: "project", projectId: "p", folder: "/projects/app" },
      },
    ],
  ]);
  expect(screen.getByLabelText("Existing draft")).toHaveProperty("value", "Keep my draft");
  expect(env.list).toHaveBeenCalledTimes(2);
  expect(env.projects).toHaveBeenCalledTimes(2);
  expect(env.invoke.mock.calls.map((call) => call[0])).toEqual([
    "thread_workspace_read",
    "host_git_info",
    "thread_workspace_read",
    "thread_workspace_move",
  ]);
  expect(env.invoke.mock.calls[0][1]).toEqual({ owner });
});
it("pins a finished turn's fresh server stamp even before the open pane reloads", async () => {
  env.list.mockResolvedValue({ threads: [{ ...source, session_version: 4, last_seq: 10 }] });
  const { signal, review } = await request();
  await review.move(review.projects[0], signal);
  expect(env.row.session_version).toBe(3);
  expect(env.invoke.mock.calls[0][1].owner).toEqual({ ...owner, sessionVersion: 4, lastSeq: 10 });
  expect(writes()[0][1].owner).toEqual({ ...owner, sessionVersion: 4, lastSeq: 10 });
});
it("offers return to the original thread folder without granting access or remapping a project", async () => {
  const expected = {
    revision: "old",
    target: { kind: "project", projectId: "p", folder: "/projects/app" },
  };
  env.invoke.mockResolvedValueOnce(expected).mockResolvedValueOnce(expected);
  open();
  await select(/Thread folder/);
  expect(screen.queryByRole("radio", { name: /App/ })).toBeNull();
  click("Move thread");
  await waitFor(() => expect(env.notice).toHaveBeenCalled());
  expect(writes()).toEqual([
    ["thread_workspace_move", { owner, expected, target: { kind: "scratch" } }],
  ]);
});
it("uses only the OS-picked linked directory and rechecks the grant before writing", async () => {
  open();
  await screen.findByText(/App/);
  click("Choose linked folder");
  await screen.findByText(/Next local session.*docs/);
  expect(env.pick).toHaveBeenCalledWith({ folders: true, title: expect.any(String) });
  expect(writes()).toHaveLength(0);
  click("Move thread");
  await waitFor(() => expect(env.notice).toHaveBeenCalled());
  expect(env.invoke.mock.calls.filter(([name]) => name === "host_git_info")).toEqual([
    ["host_git_info", { account: "me", path: "/docs" }],
    ["host_git_info", { account: "me", path: "/docs" }],
  ]);
  expect(writes()).toEqual([
    [
      "thread_workspace_move",
      { owner, expected: original, target: { kind: "directory", folder: "/docs" } },
    ],
  ]);
});
it("closes on a Space switch while an asynchronous picker is open", async () => {
  let finish!: (items: string[]) => void;
  env.pick.mockReturnValue(
    new Promise<string[]>((resolve) => {
      finish = resolve;
    }),
  );
  open();
  await screen.findByText(/App/);
  click("Choose linked folder");
  act(() => env.switchSpace());
  await act(async () => finish(["/stale"]));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.invoke).toHaveBeenCalledTimes(1);
});
it("disables a busy thread and excludes paired, imported and versioned threads", () => {
  const view = render(<View device="" />);
  expect(screen.queryByRole("button", { name: action })).toBeNull();
  for (const change of [{ queued: 1 }, { lease_user_id: "me" }, { run_message_id: "one" }]) {
    env.row = { ...source, ...change };
    view.rerender(<View />);
    expect(screen.getByRole("button", { name: action })).toHaveProperty("disabled", true);
  }
  for (const change of [{ imported: true }, { members: ["other"] }, { environment_revision: 1 }]) {
    env.row = { ...source, ...change };
    view.rerender(<View />);
    expect(screen.queryByRole("button", { name: action })).toBeNull();
  }
});
it("omits ambiguous, archived, foreign, inaccessible and unlinked projects", async () => {
  env.projects.mockResolvedValue({
    projects: [
      project,
      project,
      { ...project, id: "old", archived_at: "yesterday" },
      { ...project, id: "team", space_id: "team" },
      { ...project, id: "other", owner_user_id: "them" },
      { ...project, id: "unavailable", role: undefined },
      { ...project, id: "unlinked" },
    ],
  });
  env.link.mockReturnValue(undefined);
  const { review } = await request();
  expect(review.projects).toHaveLength(0);
  expect(env.link).toHaveBeenCalledTimes(1);
});
const stale = (patch: Partial<typeof env>) => () => Object.assign(env, patch);
const listed = (patch: Partial<AgentThreadRow>) => () =>
  env.list.mockResolvedValue({ threads: [{ ...source, ...patch }] });
it.each([
  ["session", stale({ account: "other" })],
  ["profile", stale({ profile: "other" })],
  ["window", stale({ windowId: "other" })],
  ["Space", stale({ personal: false })],
  ["Space owner", stale({ spaceOwner: "them" })],
  ["read-only window", stale({ referenceOnly: true })],
  ["device", stale({ picked: "dev_remote" })],
  ["registered device", stale({ header: "dev_remote" })],
  ["in-flight send", stale({ pending: [{}] })],
  ["local queue", stale({ queue: [{}] })],
  ["running turn", stale({ live: { turn: {} } })],
  ["server lease", listed({ lease_user_id: "me" })],
  ["server queue", listed({ queued: 1 })],
  ["last sequence", listed({ last_seq: 10 })],
  ["CLI session", listed({ session_version: 4 })],
  ["checkout link", () => env.link.mockReturnValue({ generation: 1, folder: "/elsewhere" })],
  [
    "checkout generation",
    () => env.link.mockReturnValue({ generation: 2, folder: "/projects/app" }),
  ],
  [
    "project revision",
    () => env.projects.mockResolvedValue({ projects: [{ ...project, revision: 3 }] }),
  ],
  [
    "workspace revision",
    () =>
      env.invoke
        .mockResolvedValueOnce(null)
        .mockResolvedValueOnce({ ...original, revision: "new" }),
  ],
  ["folder grant", () => env.invoke.mockRejectedValueOnce(Error("revoked"))],
] as const)("rejects a stale %s after the user saw a project", async (_name, change) => {
  const { signal, review } = await request();
  change();
  await expect(review.move(review.projects[0], signal)).rejects.toThrow();
  expect(writes()).toHaveLength(0);
});
it("binds move to the original request and refuses fabricated or repeated choices", async () => {
  const { signal, review } = await request();
  await expect(review.move({ ...review.projects[0] }, signal)).rejects.toThrow();
  await expect(review.move(review.projects[0], new AbortController().signal)).rejects.toThrow();
  await review.move(review.projects[0], signal);
  await expect(review.move(review.projects[0], signal)).rejects.toThrow();
  expect(writes()).toHaveLength(1);
});
const promotions = () =>
  env.invoke.mock.calls.filter(([name]) => name === "thread_workspace_promote");
it("creates a project for the existing thread only after review and opens its verified project later", async () => {
  env.row = { ...source, title: "Roadmap" };
  env.list.mockResolvedValue({ threads: [env.row] });
  const view = render(<View />);
  click("Turn into project");
  const input = await screen.findByLabelText("Project name");
  expect(input).toHaveProperty("value", "Roadmap");
  expect(promotions()).toHaveLength(0);
  fireEvent.change(input, { target: { value: "/private/path" } });
  expect(screen.getByRole("button", { name: "Create project" })).toHaveProperty("disabled", true);
  fireEvent.change(input, { target: { value: "My project" } });
  click("Create project");
  await waitFor(() => expect(env.load).toHaveBeenCalledWith(place));
  expect(promotions()).toEqual([
    ["thread_workspace_promote", { owner, expected: original, name: "My project" }],
  ]);
  expect(writes()).toHaveLength(0);
  expect(env.open).not.toHaveBeenCalled();
  expect(screen.getByLabelText("Existing draft")).toHaveProperty("value", "Keep my draft");
  env.row = { ...env.row, promoted_project_id: "p" };
  env.list.mockResolvedValue({ threads: [env.row] });
  view.rerender(<View />);
  expect(screen.queryByRole("button", { name: "Turn into project" })).toBeNull();
  click("Open thread project");
  await waitFor(() =>
    expect(env.open).toHaveBeenCalledWith("/spaces/personal/tasks?project=p", true),
  );
});
it.each([
  ["queued", listed({ queued: 1 })],
  ["renamed", listed({ title: "Changed" })],
  ["already promoted", listed({ promoted_project_id: "existing" })],
  ["different session", listed({ session_version: 42 })],
  ["different owner", stale({ spaceOwner: "them" })],
  ["folder changed", () => env.invoke.mockResolvedValueOnce({ ...original, revision: "new" })],
] as const)("refuses promotion after review if %s", async (_name, change) => {
  const { review } = await request();
  change();
  await expect(review.promotion!.create("Example")).rejects.toThrow();
  expect(promotions()).toHaveLength(0);
});
it("keeps linked directories in place and never uses a sensitive title as a project name", async () => {
  env.invoke.mockResolvedValueOnce({
    revision: "latest",
    target: { kind: "directory", folder: "/local" },
  });
  expect((await request()).review.promotion).toBeUndefined();
  env.row = { ...source, title: "password=supersecret" };
  env.list.mockResolvedValue({ threads: [env.row] });
  const { review } = await request();
  expect(review.promotion?.name).toBe("");
  expect(review.promotion?.validName(env.row.title!)).toBe(false);
  expect(promotions()).toHaveLength(0);
});
