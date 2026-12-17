// Adapted from T3 Code editorPreferences.test.ts at 3230a8a3 (MIT © 2026 T3 Tools Inc.).
import { afterEach, beforeEach, it, vi, expect } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { WorkspaceCheckout } from "./WorkspaceCheckout";
const env = vi.hoisted(() => ({
  account: "alice",
  profile: "profile",
  space: "space",
  window: "window",
  generation: 1,
  focused: true,
  installed: ["cursor", "vscode"],
  invoke: vi.fn(),
  open: vi.fn(),
  verify: vi.fn(),
  source: {
    account: "alice",
    scope: JSON.stringify(["alice", "profile", "window", "space"]),
    id: "workspace",
    viewId: "view",
    root: "/trees/fix",
  },
}));
vi.mock("@/features/agents/project_repository", async (original) => ({
  ...(await original<object>()),
  repositoryForgeAPI: { status: async () => ({ staged: [], unstaged: [], untracked: [] }) },
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.window,
  spaceWindow: () => ({ spaceId: env.space }),
  useWorkspaceViewFocused: () => env.focused,
  useWorkspaceViewId: () => "view",
}));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/features/agents/personal/agent_account", async (original) => ({
  ...(await original<object>()),
  agentAccountId: () => env.account,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/shared/platform/mobile", async (original) => ({
  ...(await original<object>()),
  isMobileApp: () => false,
}));
vi.mock("./files/workspace_file_target", () => ({
  useFileTarget: Object.assign((get: (s: typeof env) => unknown) => get(env), {
    getState: () => env,
  }),
}));
const folder = {
  path: "/trees/fix",
  git: {
    repo_root: "/trees/fix",
    repo_name: "Demo",
    branch: "fix",
    bare: false,
    linked_worktree: true,
    ahead: 0,
    behind: 0,
  },
};
function frame() {
  return render(
    <TooltipProvider>
      <WorkspaceCheckout folder={folder} busy={false} onRefresh={vi.fn()} onReview={vi.fn()} />
      <textarea aria-label="Draft" />
      <button className="xterm">Terminal</button>
    </TooltipProvider>,
  );
}
const send = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const key = (opts: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement!, { code: "KeyO", key: "o", metaKey: true, ...opts });
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const show = async () => {
  expect(key()).toBe(false);
  await screen.findByText("/trees/fix");
};
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(env, {
    account: "alice",
    profile: "profile",
    space: "space",
    window: "window",
    generation: 1,
    focused: true,
    installed: ["cursor", "vscode"],
  });
  env.verify.mockResolvedValue({ worktree: true });
  env.open.mockResolvedValue(undefined);
  env.invoke.mockImplementation(async (command: string, args: { target: string }) => {
    if (command === "project_workspace_maintenance") return env.verify(args);
    if (command === "project_program_icon")
      return { installed: env.installed.includes(args.target) };
    if (command === "project_open_in") return env.open(args);
    throw Error(command);
  });
  window.addEventListener("keydown", send, true);
});
afterEach(() => {
  cleanup();
  window.removeEventListener("keydown", send, true);
  localStorage.clear();
});
it("rechecks the exact local root and editor, remembers a successful choice and falls back if unavailable", async () => {
  frame();
  await show();
  expect(env.open).not.toHaveBeenCalled();
  expect(env.verify).toHaveBeenCalledExactlyOnceWith({
    account: "alice",
    workspaceRoot: "/trees/fix",
  });
  fireEvent.click(screen.getByRole("radio", { name: "Visual Studio Code" }));
  click("Open in Visual Studio Code");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(env.open).toHaveBeenCalledExactlyOnceWith({
    account: "alice",
    target: "vscode",
    path: "/trees/fix",
  });
  expect(env.verify).toHaveBeenCalledTimes(2);
  click("Open checkout in editor");
  await screen.findByRole("button", { name: "Open in Visual Studio Code" });
  click("Cancel");
  env.installed = ["cursor"];
  await show();
  expect(screen.getByRole("button", { name: "Open in Cursor" })).toBeTruthy();
  expect(env.open).toHaveBeenCalledOnce();
});
it.each([
  "device",
  "profile",
  "window",
  "space",
  "account",
  "folder",
  "owner",
  "unlinked",
  "editor",
])("refuses stale approval after a %s change", async (kind) => {
  frame();
  await show();
  if (kind === "device") env.generation++;
  if (kind === "profile") env.profile = "new";
  if (kind === "window") env.window = "new";
  if (kind === "space") env.space = "new";
  if (kind === "account") env.account = "other";
  if (kind === "folder") env.source = { ...env.source };
  if (kind === "owner") env.verify.mockRejectedValue(Error("denied"));
  if (kind === "unlinked") env.verify.mockResolvedValue(null);
  if (kind === "editor") env.installed = ["vscode"];
  click("Open in Cursor");
  await waitFor(() =>
    expect(screen.queryByRole("dialog") === null || screen.queryByRole("alert") !== null).toBe(
      true,
    ),
  );
  expect(env.open).not.toHaveBeenCalled();
});
it("does not record failed launches, scan before invoking or redirect a terminal or text editor", async () => {
  env.open.mockRejectedValue(Error("missing"));
  frame();
  for (const field of [screen.getByRole("textbox"), screen.getByText("Terminal")]) {
    field.focus();
    expect(key()).toBe(true);
    field.blur();
  }
  expect(key({ repeat: true })).toBe(true);
  expect(key({ isComposing: true })).toBe(true);
  expect(env.invoke).not.toHaveBeenCalled();
  await show();
  fireEvent.click(screen.getByRole("radio", { name: "Visual Studio Code" }));
  click("Open in Visual Studio Code");
  await screen.findByRole("alert");
  click("Cancel");
  await show();
  expect(screen.getByRole("button", { name: "Open in Cursor" })).toBeTruthy();
});
it("rejects absent editors and a hidden workspace", async () => {
  env.focused = false;
  const view = frame();
  expect(key()).toBe(true);
  expect(screen.queryByRole("button", { name: "Open checkout in editor" })).toBeNull();
  view.unmount();
  env.focused = true;
  env.installed = [];
  frame();
  await show();
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(env.open).not.toHaveBeenCalled();
});
