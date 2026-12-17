import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { usePrivateThreadActions } from "./PrivateThreadActions";
import { checkedTitle, titlePrompt } from "./private_thread_actions";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import type { AgentProfile } from "@/shared/schemas";
import type { AgentThreadRow, OpenedMessage } from "./thread_types";

const place = {
  spaceId: "space",
  channelId: "channel",
  projectId: "project",
  threadId: "thread",
  agentId: "agent",
};
const agent = {
  id: "agent",
  name: "Ada",
  role: "Reviewer",
  instructions: "Read carefully",
  enabled: true,
  engine: "codex",
  space_id: "space",
  owner_user_id: "me",
} as AgentProfile;
const row: AgentThreadRow = {
  id: "thread",
  space_id: "space",
  conversation_id: "channel",
  maker_user_id: "me",
  members: [],
  title: "Old",
  main: false,
  queued: 0,
  last_seq: 1,
  read_seq: 1,
  lease_user_id: null,
  title_by: null,
  session_version: 1,
  open: true,
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-02T00:00:00Z",
};
const history = (text: string) =>
  [
    {
      text,
      row: { thread_id: "thread", id: "message", seq: 1, sender_user_id: "me", kind: "person" },
    },
  ] as OpenedMessage[];
const env = vi.hoisted(() => ({
  active: true,
  projects: vi.fn(),
  invoke: vi.fn(),
  owner: "me",
  local: "here",
  engine: "codex",
  picked: "",
  supported: true,
  session: "session",
  here: "here",
  loaded: [] as OpenedMessage[],
  start: vi.fn(),
  fresh: vi.fn(),
  list: vi.fn(),
  run: vi.fn(),
  stop: vi.fn(),
  save: vi.fn(),
  load: vi.fn(),
  create: vi.fn(),
  notice: vi.fn(),
  result: "Refactor onboarding",
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({ spaceProjects: env.projects }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => env.owner }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => env.owner,
  readAPISessionGeneration: () => env.session,
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/shared/platform/mobile", async (original) => ({
  ...(await original<object>()),
  isMobileApp: () => false,
}));

vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => env.active,
  currentProfile: () => ({ id: "profile" }),
  currentWindowId: () => "window",
  spaceWindow: () => ({ spaceId: "space" }),
}));
vi.mock("@/features/agents/context-panel/panes/panel_thread", () => ({
  panelIdentity: () => env.session,
  panelThread: (_target: unknown, _id: string, identity: string) =>
    identity === env.session ? row : undefined,
}));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["codex"],
  ENGINE_NAMES: { codex: "Codex" },
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": env.local }),
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ accountId: env.owner, agents: [agent] }) },
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  listEngines: async () => [
    {
      id: "codex",
      installed: true,
      supportsPrivateScratch: env.supported,
      modes: [{ kind: "plans" }],
    },
  ],
}));
vi.mock("@/features/agents/conversations/ask/local_agent_draft", () => ({
  verifyLocalAgentTarget: env.fresh,
  createLinkedPromptDraft: env.create,
}));
vi.mock("./channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({
      localDeviceId: env.here,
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
        thread: { place, loaded: true, pending: [], live: {}, queue: [], messages: env.loaded },
      },
    }),
  },
}));
vi.mock("./thread_api", () => ({ threadAPI: { list: env.list, update: env.save } }));
vi.mock("./private_file_run", () => ({ runPrivateTurn: env.start }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: env.notice }));
function View({ enabled = true }: { enabled?: boolean }) {
  const root = useRef<HTMLDivElement>(null);
  const { actions, dialog } = usePrivateThreadActions({
    account: "me",
    place,
    agent,
    root,
    enabled,
    project: "Atlas",
  });
  return (
    <div ref={root}>
      <textarea aria-label="Existing draft" defaultValue="Unsent note" />
      {actions.map((a) => (
        <button key={a.id} onClick={a.onSelect}>
          {a.label}
        </button>
      ))}
      {dialog}
    </div>
  );
}
const send = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
function keyboard(title: boolean) {
  const field = screen.getByLabelText("Existing draft");
  field.focus();
  return fireEvent.keyDown(field, {
    key: title ? "u" : "D",
    code: title ? "KeyU" : "KeyD",
    metaKey: true,
    altKey: true,
    shiftKey: !title,
  });
}
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(env, {
    active: true,
    owner: "me",
    local: "here",
    engine: "codex",
    here: "here",
    picked: "",
    supported: true,
    session: "session",
    loaded: history("Improve onboarding"),
    result: "Refactor onboarding",
  });
  env.fresh.mockResolvedValue({
    ctx: { guard: vi.fn() },
    channel: { project_id: "project" },
    agent,
  });
  env.list.mockResolvedValue({ threads: [row] });
  env.invoke.mockImplementation(async (command) => {
    if (command === "repository_requirements") return { git: true, clone: "/projects/demo" };
    if (command === "project_workspace_maintenance") return { worktree: false };
    if (command === "project_program_icon") return { installed: true };
    return [{ engine: env.engine, enabled: true }];
  });
  env.projects.mockResolvedValue({
    projects: [
      {
        id: "project",
        space_id: "space",
        role: "member",
        repository_url: "https://git.example/demo",
      },
    ],
  });
  env.start.mockImplementation((verify, update, prepare) => {
    update({ phase: "preparing" });
    void prepare(verify)
      .then((request: { prompt: string }) => {
        env.run(request);
        if (env.result) update({ phase: "completed", message: { content: env.result } });
      })
      .catch(() => update({ phase: "failed" }));
    return env.stop;
  });
  useSettingsStore.setState({
    shortcuts: hydrateShortcutsSnapshot({
      path: "test",
      overrides: [{ commandId: "thread.regenerateTitle", primary: "Cmd+Option+U" }],
    }),
  });
  window.addEventListener("keydown", send, true);
});
afterEach(() => {
  cleanup();
  window.removeEventListener("keydown", send, true);
  useSettingsStore.setState({ shortcuts: null });
});
it("stages only the new prompt for this project and computer after confirmation", async () => {
  render(<View />);
  expect(keyboard(false)).toBe(false);
  expect(env.create).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Unsent prompt"), {
    target: { value: "Check release notes" },
  });
  click("Place draft");
  await waitFor(() =>
    expect(env.create).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        agentId: "agent",
        channelId: "channel",
        projectId: "project",
        engine: "codex",
      }),
      "Check release notes",
      expect.any(Function),
      undefined,
      "here",
      true,
    ),
  );
  expect((screen.getByLabelText("Existing draft") as HTMLTextAreaElement).value).toBe(
    "Unsent note",
  );
  expect(env.run).not.toHaveBeenCalled();
});
it("requires separate provider and title approvals and runs only a private plan session", async () => {
  render(<View />);
  expect(keyboard(true)).toBe(false);
  expect(screen.getByText(/Improve onboarding/)).toBeTruthy();
  expect(screen.getByText(/Read carefully/)).toBeTruthy();
  expect(env.run).not.toHaveBeenCalled();
  click("Generate title");
  const title = (await screen.findByLabelText("Thread title")) as HTMLInputElement;
  expect(title.value).toBe("Refactor onboarding");
  expect(env.run).toHaveBeenCalledOnce();
  const request = env.run.mock.calls[0][0];
  expect(request).toMatchObject({
    engineId: "codex",
    agentId: "agent",
    privateScratchRun: { accountId: "me" },
    permissionMode: "plan",
    collaborationMode: "plan",
    context: [],
  });
  for (const key of [
    "spaceId",
    "channelId",
    "conversationId",
    "attachmentIds",
    "parentRunId",
    "deviceContexts",
  ])
    expect(request).not.toHaveProperty(key);
  expect(request.prompt).not.toContain("Unsent note");
  expect(env.save).not.toHaveBeenCalled();
  fireEvent.change(title, { target: { value: "Onboarding copy" } });
  click("Save title");
  await waitFor(() =>
    expect(env.save).toHaveBeenCalledExactlyOnceWith("space", "channel", "thread", {
      title: "Onboarding copy",
    }),
  );
  expect(env.load).toHaveBeenCalledExactlyOnceWith(place);
});
it.each([
  "session",
  "device",
  "project",
  "agent",
  "history",
  "mode",
  "owner",
  "sequence",
  "rename",
  "hosted",
  "participants",
  "environment",
])("blocks generation when %s changed", async (reason) => {
  render(<View />);
  keyboard(true);
  switch (reason) {
    case "session":
      env.session = "other";
      break;
    case "device":
      env.local = "other";
      break;
    case "project":
      env.fresh.mockResolvedValue({
        ctx: { guard: vi.fn() },
        channel: { project_id: "another" },
        agent,
      });
      break;
    case "agent":
      env.engine = "claude";
      break;
    case "history":
      env.loaded = history("Other");
      break;
    case "mode":
      env.supported = false;
      break;
    case "owner":
      env.owner = "other";
      break;
    case "sequence":
      env.list.mockResolvedValue({ threads: [{ ...row, last_seq: 2 }] });
      break;
    case "rename":
      env.list.mockResolvedValue({ threads: [{ ...row, title: "Other" }] });
      break;
    case "participants":
      env.list.mockResolvedValue({ threads: [{ ...row, members: ["other"] }] });
      break;
    case "environment":
      env.list.mockResolvedValue({ threads: [{ ...row, environment_revision: 1 }] });
      break;
    case "hosted":
      env.picked = "another";
      break;
  }
  click("Generate title");
  if (reason !== "session") await screen.findByRole("alert");
  expect(env.run).not.toHaveBeenCalled();
  expect(env.save).not.toHaveBeenCalled();
});
it("refuses to overwrite a concurrent rename", async () => {
  render(<View />);
  keyboard(true);
  click("Generate title");
  await screen.findByLabelText("Thread title");
  env.list.mockResolvedValue({ threads: [{ ...row, title: "Other" }] });
  click("Save title");
  await screen.findByRole("alert");
  expect(env.save).not.toHaveBeenCalled();
});
it("cancels the local run when its owner disappears", async () => {
  env.result = "";
  const view = render(<View />);
  keyboard(true);
  click("Generate title");
  await waitFor(() => expect(env.run).toHaveBeenCalledOnce());
  view.rerender(<View enabled={false} />);
  expect(env.stop).toHaveBeenCalledOnce();
  expect(env.save).not.toHaveBeenCalled();
});
it("never reflects credentials or foreign history, and bounds old content", () => {
  env.loaded = history("api_key=fake-test");
  render(<View />);
  keyboard(true);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.start).not.toHaveBeenCalled();
  expect(() => titlePrompt(history("text"), "other", "thread", "Title", false)).toThrow();
  const preview = titlePrompt(
    history("first" + "x".repeat(9000) + "last"),
    "me",
    "thread",
    "Old",
    false,
  );
  expect(preview).toContain("Earlier content omitted");
  expect(preview).not.toContain("first");
  expect(preview).toContain("last");
  for (const invalid of ["a\nb", "a\u202Eb", "api_key=sample", "/private/path", "a".repeat(121)])
    expect(() => checkedTitle(invalid)).toThrow();
});

it("refuses incomplete history before exposing a provider preview", () => {
  env.loaded[0].row.seq = 2;
  render(<View />);
  keyboard(true);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.start).not.toHaveBeenCalled();
});

it("opens only the explicitly reviewed project clone from a private thread", async () => {
  render(<View />);
  click("Open project checkout in editor");
  await screen.findByText("/projects/demo");
  expect(env.invoke).toHaveBeenCalledWith("repository_requirements", {
    url: "https://git.example/demo",
    account: "me",
    checkRemote: false,
  });
  expect(env.invoke.mock.calls.map((row) => row[0])).not.toContain("project_open_in");
  click("Open in Cursor");
  await waitFor(() =>
    expect(env.invoke).toHaveBeenCalledWith("project_open_in", {
      account: "me",
      path: "/projects/demo",
      target: "cursor",
    }),
  );
  expect(env.projects).toHaveBeenCalledTimes(2);
  expect(env.run).not.toHaveBeenCalled();
  expect(env.save).not.toHaveBeenCalled();
});
it.each(["origin", "roster", "editor", "device"])(
  "blocks a changed project editor destination (%s)",
  async (reason) => {
    render(<View />);
    click("Open project checkout in editor");
    await screen.findByText("/projects/demo");
    if (reason === "origin")
      env.invoke.mockResolvedValueOnce({ git: true, clone: "/private/changed" });
    if (reason === "roster")
      env.projects.mockResolvedValue({
        projects: [
          {
            id: "project",
            space_id: "different",
            role: "member",
            repository_url: "https://git.example/demo",
          },
        ],
      });
    if (reason === "editor")
      env.projects.mockResolvedValue({
        projects: [
          {
            id: "project",
            space_id: "space",
            role: "guest",
            repository_url: "https://git.example/demo",
          },
        ],
      });
    if (reason === "device") env.picked = "remote";
    click("Open in Cursor");
    await screen.findByRole("alert");
    expect(env.invoke.mock.calls.map((row) => row[0])).not.toContain("project_open_in");
  },
);
