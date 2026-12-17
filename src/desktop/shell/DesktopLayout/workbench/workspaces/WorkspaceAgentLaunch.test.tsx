import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkspaceAgentLaunch } from "./WorkspaceAgentLaunch";
import { sessionKey, sessionIds } from "./workspace_sessions";

const fixture = vi.hoisted(() => ({
  invoke: vi.fn(),
  extras: vi.fn(),
  version: "0.68.0",
  enabled: true,
  started: vi.fn(),
  manage: vi.fn(),
  cancel: vi.fn(),
  reopen: vi.fn(),
  surface: vi.fn(),
  suspended: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: fixture.invoke }));
vi.mock("@/features/app-windows", () => ({ setBrowserWebviewsSuspended: fixture.suspended }));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["claude", "codex", "grok", "agy", "gemini"],
  ENGINE_NAMES: {
    claude: "Claude Code",
    codex: "Codex",
    grok: "Grok CLI",
    agy: "Antigravity",
    gemini: "Gemini CLI",
  },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "alice" }));
vi.mock("@/features/agents/context-panel/terminal/terminal_store", () => ({
  modeTerminalKey: (scope: string) => scope,
  useTerminalStore: { getState: () => ({ tabsByChat: {}, reopenTab: fixture.reopen }) },
}));
vi.mock("@/features/agents/context-panel/terminal/mode_sessions", () => ({
  modeIdPrefix: "mode-terminal-",
  recoverModeTabs: vi.fn(),
}));
vi.mock("@/features/agents/context-panel/terminal/terminal_surface", () => ({
  selectTerminalSurface: fixture.surface,
}));
vi.mock("@/features/agents/context-panel/terminal/choose_terminal_folder", () => ({}));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/context-panel/terminal/mode_launch")),
  listTerminalAgents: fixture.extras,
  useEnginesList: () => ({
    data: [
      { id: "codex", installed: true },
      { id: "claude", installed: true },
      { id: "gemini", installed: true, version: fixture.version },
    ],
  }),
}));

const props = {
  scope: JSON.stringify(["alice", "profile", "view", "alpha"]),
  account: "alice",
  workspaceId: "workspace",
  folder: "/approved/trees/feature",
  onStarted: fixture.started,
  onManage: fixture.manage,
  onCancel: fixture.cancel,
};
const key = sessionKey(props.scope, props.workspaceId);
const button = (name: string) => screen.getByRole("button", { name });
beforeEach(() => {
  vi.clearAllMocks();
  fixture.version = "0.68.0";
  fixture.enabled = true;
  fixture.extras.mockResolvedValue([]);
  fixture.invoke.mockImplementation(async (name: string) => {
    if (name === "engine_channels_list")
      return [{ engine: "gemini", enabled: fixture.enabled, current: null, channels: [] }];
    if (name === "host_git_info") return null;
    if (name === "project_terminal_list") return [];
    if (name === "project_terminal_agent_open") return;
    throw new Error("Unexpected invocation " + name);
  });
});
afterEach(() => {
  cleanup();
  sessionStorage.removeItem(key);
});

it("only launches the explicitly selected installed CLI in a fresh, scoped worktree PTY", async () => {
  render(<WorkspaceAgentLaunch {...props} />);
  expect(screen.getByText(props.folder)).toBeTruthy();
  expect(button("Grok CLI").hasAttribute("disabled")).toBe(true);
  fireEvent.click(button("Codex"));
  expect(fixture.invoke).not.toHaveBeenCalled();
  fireEvent.click(button("Start Codex"));
  await waitFor(() => expect(fixture.started).toHaveBeenCalledOnce());
  const [id] = sessionIds(key);
  expect(id).toMatch(/^mode-terminal-agent-[0-9a-f-]{36}$/);
  expect(fixture.invoke.mock.calls).toEqual([
    ["host_git_info", { account: "alice", path: props.folder }],
    ["project_terminal_list", { modeScope: props.scope }],
    [
      "project_terminal_agent_open",
      { account: "alice", id, folder: props.folder, modeScope: props.scope, engine: "codex" },
    ],
  ]);
  expect(fixture.reopen).toHaveBeenCalledExactlyOnceWith(props.scope, id, props.folder);
  expect(fixture.surface).toHaveBeenCalledExactlyOnceWith(props.scope, "shells");
  expect(sessionStorage.getItem(key)).toEqual(JSON.stringify([id]));
});

it("fails closed when a running host cannot start workspace agents", async () => {
  fixture.invoke
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce([])
    .mockRejectedValueOnce("Update the running Misty host.");
  render(<WorkspaceAgentLaunch {...props} />);
  fireEvent.click(button("Start Claude Code"));
  await screen.findByText("Update the running Misty host.");
  expect(fixture.invoke).toHaveBeenCalledTimes(3);
  expect(fixture.reopen).not.toHaveBeenCalled();
  expect(fixture.started).not.toHaveBeenCalled();
  expect(sessionIds(key)).toEqual([]);
});
it("cancels if the view changes before the checkout can be verified", async () => {
  let done!: () => void;
  fixture.invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        done = () => resolve(null);
      }),
  );
  const view = render(<WorkspaceAgentLaunch {...props} />);
  fireEvent.click(button("Start Claude Code"));
  view.unmount();
  await act(async () => done());
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
  expect(fixture.started).not.toHaveBeenCalled();
  expect(fixture.suspended).toHaveBeenLastCalledWith(false, "workbench-start-agent");
});

it("starts Gemini in the approved checkout only after an explicit choice and official channel check", async () => {
  render(<WorkspaceAgentLaunch {...props} />);
  fireEvent.click(button("Gemini CLI"));
  expect(fixture.invoke).not.toHaveBeenCalled();
  fireEvent.click(button("Start Gemini CLI"));
  await waitFor(() => expect(fixture.started).toHaveBeenCalledOnce());
  const [id] = sessionIds(key);
  expect(fixture.invoke.mock.calls).toEqual([
    ["host_git_info", { account: "alice", path: props.folder }],
    ["engine_channels_list"],
    ["project_terminal_list", { modeScope: props.scope }],
    [
      "project_terminal_agent_open",
      { account: "alice", id, folder: props.folder, modeScope: props.scope, engine: "gemini" },
    ],
  ]);
});
it("keeps an outdated Gemini CLI visible with update guidance and disables starting it", () => {
  fixture.version = "0.67.0";
  render(<WorkspaceAgentLaunch {...props} />);
  expect(button("Gemini CLI").hasAttribute("disabled")).toBe(true);
  expect(screen.getByText(/Requires Gemini CLI 0.68.0/)).toBeTruthy();
  expect(fixture.invoke).not.toHaveBeenCalled();
});
it("does not open a new PTY if the Gemini channel is disabled before starting", async () => {
  fixture.enabled = false;
  render(<WorkspaceAgentLaunch {...props} />);
  fireEvent.click(button("Gemini CLI"));
  fireEvent.click(button("Start Gemini CLI"));
  await screen.findByText(/Enable Gemini CLI/);
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect(fixture.started).not.toHaveBeenCalled();
});

it("finds terminal-only CLIs across name and ID and only opens a PTY after explicit selection and Start", async () => {
  fixture.extras.mockResolvedValue([
    { id: "copilot", name: "GitHub Copilot" },
    { id: "dsh", name: "DeepSeek Harness" },
  ]);
  render(<WorkspaceAgentLaunch {...props} />);
  await screen.findByText("DeepSeek Harness");
  expect(fixture.extras).toHaveBeenCalledExactlyOnceWith(props.scope);
  expect(screen.getAllByText("Terminal only")).toHaveLength(2);
  expect(button("Start Claude Code")).toBeTruthy();
  const query = screen.getByRole("searchbox", { name: "Find an agent" });
  fireEvent.change(query, { target: { value: "DSH deep" } });
  expect(screen.queryByText("GitHub Copilot")).toBeNull();
  expect(button("Start agent").hasAttribute("disabled")).toBe(true);
  fireEvent.keyDown(query, { key: "Enter" });
  expect(document.activeElement).toBe(button("DeepSeek Harness"));
  fireEvent.click(button("DeepSeek Harness"));
  expect(fixture.invoke).not.toHaveBeenCalled();
  fireEvent.change(query, { target: { value: "nothing installed" } });
  expect(screen.getByText("No matching agents.")).toBeTruthy();
  expect(button("Start agent").hasAttribute("disabled")).toBe(true);
  fireEvent.change(query, { target: { value: "" } });
  fireEvent.click(button("Start DeepSeek Harness"));
  await waitFor(() => expect(fixture.started).toHaveBeenCalledOnce());
  const [id] = sessionIds(key);
  expect(fixture.invoke).toHaveBeenLastCalledWith("project_terminal_agent_open", {
    account: "alice",
    id,
    folder: props.folder,
    modeScope: props.scope,
    engine: "dsh",
  });
  expect(sessionStorage.getItem(key)).toBe(JSON.stringify([id]));
});
it("drops an old Space's late inventory and preserves standard launchers on older hosts", async () => {
  let resolve!: (value: unknown) => void;
  fixture.extras
    .mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolve = r;
        }),
    )
    .mockRejectedValueOnce(new Error("old host"));
  const view = render(<WorkspaceAgentLaunch {...props} />);
  await waitFor(() => expect(fixture.extras).toHaveBeenCalledOnce());
  const scope = JSON.stringify(["alice", "profile", "view", "beta"]);
  view.rerender(<WorkspaceAgentLaunch {...props} scope={scope} />);
  await waitFor(() => expect(fixture.extras).toHaveBeenLastCalledWith(scope));
  await act(async () => resolve([{ id: "copilot", name: "GitHub Copilot" }]));
  expect(screen.queryByText("GitHub Copilot")).toBeNull();
  for (const name of ["Claude Code", "Codex", "Antigravity", "Grok CLI", "Gemini CLI"])
    expect(button(name)).toBeTruthy();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "agy" } });
  expect(button("Antigravity").hasAttribute("disabled")).toBe(true);
  expect(fixture.invoke).not.toHaveBeenCalled();
});
it("clears the extra selection and an in-flight launch on checkout change", async () => {
  fixture.extras.mockResolvedValue([{ id: "aider", name: "Aider" }]);
  let done!: () => void;
  fixture.invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        done = () => resolve(null);
      }),
  );
  const view = render(<WorkspaceAgentLaunch {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Aider" }));
  fireEvent.click(button("Start Aider"));
  view.rerender(<WorkspaceAgentLaunch {...props} folder="/another" />);
  await act(async () => done());
  expect(button("Start Claude Code")).toBeTruthy();
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
  expect(fixture.started).not.toHaveBeenCalled();
});
it("keeps Claude Agent Teams distinct from the standard Claude CLI for the full search and confirmation", async () => {
  const name = "Claude Agent Teams (in-process)";
  fixture.extras.mockResolvedValue([{ id: "claude-agent-teams", name }]);
  render(<WorkspaceAgentLaunch {...props} />);
  await screen.findByRole("button", { name });
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "teams claude" } });
  expect(screen.queryByText("Claude Code")).toBeNull();
  fireEvent.click(button(name));
  expect(button("Start " + name)).toBeTruthy();
  expect(fixture.invoke).not.toHaveBeenCalled();
  fireEvent.click(button("Start " + name));
  await waitFor(() => expect(fixture.started).toHaveBeenCalledOnce());
  expect(fixture.invoke).toHaveBeenLastCalledWith(
    "project_terminal_agent_open",
    expect.objectContaining({ engine: "claude-agent-teams", modeScope: props.scope }),
  );
});
