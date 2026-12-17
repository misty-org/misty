import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { Space, SpaceProject } from "@/features/spaces";
import {
  followProjectCheckouts,
  useProjectRepositoryStore,
} from "@/features/spaces/tasks/project_repository_store";
import { projectRemote, useProjectControls } from "./ProjectCheckout";

const env = vi.hoisted(() => ({
  account: "user",
  profile: "one",
  spaceId: "space",
  windowId: "window",
  session: 7,
  personal: true,
  ready: true,
  invoke: vi.fn(),
  reveal: vi.fn(),
  open: vi.fn(),
  workspace: vi.fn(),
  register: vi.fn(),
  pin: vi.fn(),
  notice: vi.fn(),
}));
vi.mock("@misty/ui", async (actual) => ({
  ...(await actual<object>()),
  notify: env.notice,
  MenuItem: ({ label, onSelect }: { label: string; onSelect(): void }) => (
    <button onClick={onSelect}>{label}</button>
  ),
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/spaces", async () => ({
  ...(await import("@/features/spaces/tasks/project_repository_store")),
  useSpacesStore: Object.assign(() => env.ready, {
    getState: () => ({
      snapshotReady: env.ready,
      referenceOnly: false,
      spaces: [{ id: env.spaceId, is_personal: env.personal, owner_user_id: "user" }],
    }),
  }),
}));
vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: () => () => undefined,
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.windowId,
  spaceWindow: () => ({ spaceId: env.spaceId }),
  useSpaceWindowStore: { subscribe: () => () => undefined },
}));
vi.mock("@/desktop/shell/DesktopLayout/shell_modes", () => ({
  navigationKey: (...owner: string[]) => JSON.stringify(owner),
  useNavigationOwner: () => ({
    account: env.account,
    profile: env.profile,
    windowId: env.windowId,
  }),
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "test:account-changed",
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.session,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/shortcuts", () => ({
  registerShortcutSurface: env.register,
  useShortcutLabel: () => "custom",
}));
vi.mock("./workspaces/catalog", () => ({ requestWorkspace: { run: env.workspace } }));
vi.mock("./worktrees", () => ({ revealWorktree: env.reveal }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: env.open }));

const project = {
  id: "p",
  name: "Notes",
  space_id: "space",
  owner_user_id: "user",
  revision: 1,
  repository_url: "git@github.com:Owner/Project.git",
} as SpaceProject;
const scope = JSON.stringify(["user", "one", "window", "space"]);
const path = "/local/Project";
const checkout = { remoteKey: "github.com/Owner/Project", path };
let owner: ReturnType<typeof followProjectCheckouts>;
const read = () => useProjectRepositoryStore.getState().byProjectId.p;
function Screen({
  item = project,
  linked = false,
  desktop = true,
}: {
  item?: SpaceProject;
  linked?: boolean;
  desktop?: boolean;
}) {
  const space = { id: "space", is_personal: env.personal, owner_user_id: "user" } as Space;
  const controls = useProjectControls(scope, space, [item], desktop);
  const row = controls.row(item, linked ? { id: "p", path, name: "Notes" } : undefined);
  return (
    <TooltipProvider>
      <button
        ref={(node) => {
          if (node && row.pin) return row.pin.bind(node, env.pin);
        }}
      >
        Project row
      </button>
      {row.actions}
      {controls.dialog}
    </TooltipProvider>
  );
}
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(env, {
    account: "user",
    profile: "one",
    spaceId: "space",
    windowId: "window",
    session: 7,
    personal: true,
    ready: true,
  });
  owner = followProjectCheckouts(
    () => env,
    async () => false,
  );
  env.invoke.mockResolvedValue(checkout);
  env.open.mockResolvedValue(undefined);
  env.reveal.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  owner.stop();
  localStorage.clear();
});
const click = (text: string) => fireEvent.click(screen.getByText(text));
it.each(["Clone repository", "Locate checkout"])(
  "reviews the exact target before %s and stores only a matching native path",
  async (action) => {
    render(<Screen />);
    click("Clone or link repository");
    expect(screen.getByText(project.repository_url!)).toBeTruthy();
    expect(env.invoke).not.toHaveBeenCalled();
    click(action);
    await waitFor(() => expect(read()).toBe(path));
    expect(env.invoke).toHaveBeenCalledExactlyOnceWith("repository_clone", {
      account: "user",
      workbench: {
        profile: "one",
        windowId: "window",
        spaceId: "space",
        url: project.repository_url,
        existing: action === "Locate checkout",
      },
    });
    expect(env.workspace).not.toHaveBeenCalled();
  },
);
it("resolves GitHub shorthand before authorization and supports retry after picker cancellation", async () => {
  render(<Screen item={{ ...project, repository_url: undefined }} />);
  click("Clone or link repository");
  fireEvent.change(screen.getByLabelText("Repository URL"), { target: { value: "Owner/Project" } });
  expect(screen.getByText("https://github.com/Owner/Project.git")).toBeTruthy();
  expect(env.invoke).not.toHaveBeenCalled();
  env.invoke.mockResolvedValueOnce(null);
  click("Clone repository");
  await waitFor(() =>
    expect(screen.getByText("Locate checkout").closest("button")!.disabled).toBe(false),
  );
  expect(read()).toBeUndefined();
  click("Locate checkout");
  await waitFor(() => expect(read()).toBe(path));
  expect(env.invoke.mock.calls[1][1].workbench.url).toBe("https://github.com/Owner/Project.git");
});
it("routes only the focused registered project through thread.pin and rechecks ownership", () => {
  render(<Screen />);
  const [node, surface] = env.register.mock.calls[0];
  const action = surface.actions.get("thread.pin");
  expect(surface.scope).toBe("tool:threads");
  action({ target: node });
  expect(env.pin).not.toHaveBeenCalled();
  node.focus();
  action({ target: node });
  env.account = "another";
  action({ target: node });
  expect(env.pin).toHaveBeenCalledOnce();
  expect(env.invoke).not.toHaveBeenCalled();
});
it("does not write a pasted URL to a project without a shared repository", async () => {
  render(<Screen item={{ ...project, repository_url: undefined }} />);
  click("Clone or link repository");
  const field = screen.getByLabelText("Repository URL");
  fireEvent.change(field, { target: { value: "https://gitlab.com/group/sub/project.git" } });
  env.invoke.mockResolvedValueOnce({ remoteKey: "gitlab.com/group/sub/project", path });
  click("Clone repository");
  await waitFor(() => expect(read()).toBe(path));
  expect(env.invoke).toHaveBeenCalledOnce();
  expect(localStorage.getItem(useProjectRepositoryStore.getState().viewScope!)).toBe(
    JSON.stringify({ p: path }),
  );
});
it.each([
  "account",
  "profile",
  "spaceId",
  "windowId",
  "session",
  "remote",
  "project",
  "linked",
  "revoked",
] as const)("refuses late or changed %s results", async (key) => {
  const view = render(<Screen />);
  click("Clone or link repository");
  let finish!: (result: typeof checkout) => void;
  env.invoke.mockReturnValue(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  click("Clone repository");
  if (key === "session") env.session++;
  else if (key === "project") view.rerender(<Screen item={{ ...project, revision: 2 }} />);
  else if (key === "linked") useProjectRepositoryStore.getState().setCheckout("p", "/different");
  else if (key === "revoked") env.ready = false;
  else if (key !== "remote") env[key] = "other";
  await act(async () => {
    finish(key === "remote" ? { ...checkout, remoteKey: "github.com/another/project" } : checkout);
  });
  expect(read()).toBe(key === "linked" ? "/different" : undefined);
  expect(env.notice).not.toHaveBeenCalled();
});
it("offers only explicit local navigation and a sanitized repository web link", () => {
  useProjectRepositoryStore.getState().setCheckout("p", path);
  render(<Screen linked />);
  expect(screen.queryByText("Clone or link repository")).toBeNull();
  click("Open on GitHub");
  click("Show in folder");
  click("New workspace here");
  expect(env.open).toHaveBeenCalledExactlyOnceWith("https://github.com/Owner/Project");
  expect(env.reveal).toHaveBeenCalledExactlyOnceWith("user", path);
  expect(env.workspace).toHaveBeenCalledExactlyOnceWith(scope, {
    kind: "new",
    projectId: "p",
    folder: path,
  });
});
it("offers no clone for a shared Space, another owner or a web client", () => {
  env.personal = false;
  const view = render(<Screen />);
  expect(screen.queryByText("Clone or link repository")).toBeNull();
  env.personal = true;
  view.rerender(<Screen item={{ ...project, owner_user_id: "other" }} />);
  expect(screen.queryByText("Clone or link repository")).toBeNull();
  view.rerender(<Screen desktop={false} />);
  expect(screen.queryByText("Clone or link repository")).toBeNull();
});
it.each([
  "file:///tmp/r",
  "https://github.com/a/../b",
  "https://github.com/a/-b",
  "https://github.com/a/b?x=1",
  "https://user@github.com/org/repo",
  "https://github.com/org/sub/pr",
  "https://gitlab.com/a/b.git.git",
  "git@github.com://a/b",
  "git@unknown.test:a/b",
])("refuses unsupported remote %#", (url) => expect(projectRemote(url)).toBeUndefined());

const sessionId = "7".repeat(64);
const candidate = {
  engine: "claude",
  id: sessionId,
  title: "Session 1",
  modifiedMs: 1777777770000,
};
const requested = {
  account: "user",
  profile: "one",
  windowId: "window",
  spaceId: "space",
  folder: path,
  remoteKey: "github.com/Owner/Project",
};
const providers = [{ id: "claude", supportsSessionImport: true, scopedSessionImportVersion: 1 }];
const secretText =
  '<a href="file:///tmp/secret">example</a> [click](https://example.com) <script>boom</script>';
const transcript = {
  id: sessionId,
  engine: "claude",
  title: "Sensitive title",
  messages: [
    { role: "user", text: "private request" },
    { role: "assistant", text: secretText },
  ],
};
function sessionsFixture() {
  let refs = { ids: [] as string[] };
  useProjectRepositoryStore.getState().setCheckout("p", path);
  env.invoke.mockImplementation(
    async (command: string, args?: { validateOnly?: boolean; document: { ids: string[] } }) => {
      switch (command) {
        case "engine_providers_list":
          return providers;
        case "engine_sessions_discover":
          return { version: 1, sessions: args?.validateOnly ? [] : [candidate] };
        case "engine_session_import":
          return transcript;
        case "settings_session_state":
          return { revision: 1, state: refs };
        case "settings_session_commit":
          refs = args!.document;
          return { revision: 2, state: refs };
        default:
          throw Error("Unexpected action");
      }
    },
  );
  return () => refs;
}
it("offers session scans only on this person's linked desktop checkout", () => {
  const label = "Import CLI sessions";
  sessionsFixture();
  const screenView = render(<Screen />);
  expect(screen.queryByText(label)).toBeNull();
  screenView.rerender(<Screen linked desktop={false} />);
  expect(screen.queryByText(label)).toBeNull();
  screenView.rerender(<Screen linked item={{ ...project, owner_user_id: "someone" }} />);
  expect(screen.queryByText(label)).toBeNull();
  env.personal = false;
  screenView.rerender(<Screen linked />);
  expect(screen.queryByText(label)).toBeNull();
  env.personal = true;
  screenView.rerender(<Screen linked />);
  expect(screen.getByText(label)).toBeTruthy();
  expect(env.invoke).not.toHaveBeenCalled();
});
it("scans one verified checkout, reviews plain text, and stores or removes only an opaque reference", async () => {
  const saved = sessionsFixture();
  render(<Screen linked />);
  click("Import CLI sessions");
  expect(screen.getByText(path)).toBeTruthy();
  expect(env.invoke).not.toHaveBeenCalled();
  click("Scan checkout");
  await screen.findByText("Session 1");
  expect(env.invoke.mock.calls[1]).toEqual([
    "engine_sessions_discover",
    { ...requested, projectId: "p" },
  ]);
  expect(env.invoke.mock.calls.map(([op]) => op)).toEqual([
    "engine_providers_list",
    "engine_sessions_discover",
    "settings_session_state",
  ]);
  click("Review");
  await screen.findByText(secretText);
  expect(env.invoke).toHaveBeenCalledWith("engine_session_import", {
    ...requested,
    id: sessionId,
    engine: "claude",
  });
  expect(screen.getByText("private request")).toBeTruthy();
  expect(
    screen.getByLabelText("Local transcript").querySelector("a, iframe, script, img, form"),
  ).toBeNull();
  expect(saved().ids).toEqual([]);
  click("Add to project");
  await screen.findByText("Remove from project");
  expect(saved()).toEqual({ ids: [sessionId] });
  expect(env.invoke).toHaveBeenCalledWith("settings_session_commit", {
    scope: expect.stringMatching(/^cli-session-refs\.v1:[a-f0-9]{64}$/),
    revision: 1,
    document: { ids: [sessionId] },
  });
  click("Back to sessions");
  expect(screen.queryByText(secretText)).toBeNull();
  click("Review");
  await screen.findByText("Remove from project");
  click("Remove from project");
  await screen.findByText("Add to project");
  expect(saved().ids).toEqual([]);
  click("Close");
  expect(screen.queryByText(secretText)).toBeNull();
  expect(JSON.stringify(localStorage)).not.toContain("private request");
  expect(env.open).not.toHaveBeenCalled();
  expect(env.workspace).not.toHaveBeenCalled();
  expect(
    env.invoke.mock.calls.every(
      ([op, args]) =>
        [
          "engine_session_import",
          "engine_sessions_discover",
          "engine_providers_list",
          "settings_session_state",
          "settings_session_commit",
        ].includes(op) && !JSON.stringify(args ?? {}).includes("private request"),
    ),
  ).toBe(true);
});
it("does not invoke the legacy global scanner even if the old host advertises imports", async () => {
  sessionsFixture();
  env.invoke.mockResolvedValueOnce([{ id: "claude", supportsSessionImport: true }]);
  render(<Screen linked />);
  click("Import CLI sessions");
  click("Scan checkout");
  await screen.findByText(/Update Misty/);
  expect(env.invoke).toHaveBeenCalledExactlyOnceWith("engine_providers_list");
});
it.each([
  "closed",
  "space",
  "account",
  "profile",
  "window",
  "unlinked",
  "project",
  "generation",
  "revoked",
])("discards a pending transcript when %s changes", async (reason) => {
  const saved = sessionsFixture();
  const page = render(<Screen linked />);
  click("Import CLI sessions");
  click("Scan checkout");
  await screen.findByText("Session 1");
  let finish!: (value: unknown) => void;
  env.invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  click("Review");
  if (reason === "closed") click("Close");
  if (reason === "space") env.spaceId = "other";
  if (reason === "account") env.account = "other";
  if (reason === "profile") env.profile = "other";
  if (reason === "window") env.windowId = "other";
  if (reason === "unlinked") act(() => useProjectRepositoryStore.getState().clearCheckout("p"));
  if (reason === "project") page.rerender(<Screen linked item={{ ...project, revision: 2 }} />);
  if (reason === "generation") env.session++;
  if (reason === "revoked")
    act(() => {
      window.dispatchEvent(new Event("test:account-changed"));
    });
  await act(async () => finish(transcript));
  expect(screen.queryByText(secretText)).toBeNull();
  expect(screen.queryByText("Add to project")).toBeNull();
  expect(saved().ids).toEqual([]);
});
it("forgets visible transcript text on a failed grant recheck and never surfaces sensitive errors", async () => {
  sessionsFixture();
  render(<Screen linked />);
  click("Import CLI sessions");
  click("Scan checkout");
  await screen.findByText("Session 1");
  click("Review");
  await screen.findByText(secretText);
  env.invoke.mockRejectedValueOnce(new Error("secret error in ~/.claude"));
  fireEvent.focus(window);
  await screen.findByRole("alert");
  expect(env.invoke).toHaveBeenLastCalledWith("engine_sessions_discover", {
    ...requested,
    validateOnly: true,
  });
  expect(screen.queryByText(secretText)).toBeNull();
  expect(screen.queryByText(/secret error/)).toBeNull();
});
