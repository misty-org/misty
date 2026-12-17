import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { searchSettings, type SettingsContentProps } from "@/features/settings";
import { settingsAreaEntry } from "@/features/settings/SettingsRegistry";
import {
  followProjectCheckouts,
  useProjectRepositoryStore,
} from "@/features/spaces/tasks/project_repository_store";
import { ProjectsSection } from "./ProjectsSection";
import { actionFrom, actionKey, saveActions, type ProjectAction } from "./project_actions";

const project = { id: "p", key: "EX", name: "Example", space_id: "team", can_manage: true };
const host = vi.hoisted(() => ({
  account: "alice",
  profile: "desk",
  spaceId: "team",
  referenceOnly: false,
  space: { id: "team", is_personal: false, owner_user_id: "alice" },
  create: true,
  projects: [] as unknown[],
  folders: {} as Record<string, string>,
  open: vi.fn(),
  invoke: vi.fn(),
  set: vi.fn(),
  copy: vi.fn(),
  disk: new Map<string, unknown>(),
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents", () => ({ useAgentAccountId: () => host.account }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useSpaceWindowStore: () => host.spaceId,
  useProfileWindowStore: () => ({ profile: { id: host.profile }, windowId: "win" }),
}));
vi.mock("@/features/spaces", async () => ({
  ...(await import("@/features/spaces/tasks/project_repository_store")),
  ...(await import("@/features/spaces/tasks/tasks_route")),
  useSpacesStore: () => !host.referenceOnly,
  useWindowSpace: () => host.space,
  useSpaceCan: () => host.create,
  useProjectListResource: () => ({ data: host.projects }),
}));
vi.mock("./workbench/preferences", () => ({
  defaults: { sort: "default", pinned: [], collapsed: [] },
  preferences: { useEntry: () => ({ pinned: ["tab:one"] }), set: host.set },
}));
vi.mock("./workbench/workspaces/catalog", async (original) => ({
  ...(await original<object>()),
  useWorkspaceCatalog: () => ({
    items: [
      { name: "Preview", id: "w", projectId: "p" },
      { name: "Archive", id: "a", projectId: "p", archived: true },
      { name: "Other", id: "o", projectId: "other" },
    ],
  }),
}));
vi.mock("./workbench/workspaces/workspace_folder", async (original) => ({
  ...(await original<object>()),
  useWorkspaceFolders: () => host.folders,
}));

const settings = { onOpenResource: host.open } as unknown as SettingsContentProps;
const view = () => <ProjectsSection {...settings} />;
const button = (name: string) => screen.getByRole("button", { name });
const find = (name: string) => screen.findByRole("button", { name });
const command = { name: "Build", command: "npm run build", icon: "build" } as const;
const owner = { account: "alice", profile: "desk", spaceId: "team", projectId: "p", root: "/repo" };
const git = (path: string) => ({ repo_root: path, branch: "refs/heads/main", bare: false });
const file = (scripts: unknown[]) => ({
  kind: "text",
  text: JSON.stringify({ scripts }),
  truncated: false,
});
let binding: ReturnType<typeof followProjectCheckouts>;
let clipboard: PropertyDescriptor | undefined;

beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(host, {
    account: "alice",
    profile: "desk",
    spaceId: "team",
    create: true,
    referenceOnly: false,
    folders: {},
    space: { id: "team", is_personal: false, owner_user_id: "alice" },
    projects: [
      project,
      { ...project, id: "other", space_id: "another" },
      { ...project, id: "a", archived_at: "today" },
    ],
  });
  host.disk.clear();
  clipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText: host.copy },
    configurable: true,
  });
  binding = followProjectCheckouts(() => host, vi.fn());
  useProjectRepositoryStore.getState().setCheckout("p", "/repo");
  host.invoke.mockImplementation(async (name, args) => {
    if (name === "host_git_info") return git(args.path);
    if (name === "settings_session_state")
      return { revision: 7, state: host.disk.get(args.scope) ?? null };
    if (name === "settings_session_commit") {
      host.disk.set(args.scope, args.document);
      return;
    }
    if (name === "project_read_file")
      return file([
        {
          ...command,
          runOnWorktreeCreate: true,
          runOnSettle: true,
          autoOpenPreview: true,
          previewUrl: "http://localhost:4567",
        },
      ]);
    throw Error("Unexpected IPC");
  });
});
afterEach(() => {
  cleanup();
  binding.stop();
  localStorage.clear();
  if (clipboard) Object.defineProperty(navigator, "clipboard", clipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
});

it("keeps project controls searchable, uses exact Space routes, and pins the original Workbench row", async () => {
  expect(settingsAreaEntry("projects")?.id).toBe("projects");
  for (const query of ["project name", "t3.json", "checkouts"])
    expect(searchSettings(query).some((row) => row.page === "projects")).toBe(true);
  render(view());
  await find("Check file");
  expect(screen.getByText("main")).toBeTruthy();
  fireEvent.click(button("Add project"));
  fireEvent.click(button("Project settings"));
  fireEvent.click(button("View changes"));
  expect(host.open.mock.calls.map((args) => args[0])).toEqual([
    "/spaces/team/tasks?newProject=1",
    "/spaces/team/tasks?project=p&surface=settings",
    "/spaces/team/tasks?project=p&surface=diffs",
  ]);
  fireEvent.click(screen.getByRole("switch", { name: "Pin in Workbench" }));
  const [scope, toggle] = host.set.mock.calls[0]!;
  expect(JSON.parse(scope)).toEqual(["alice", "desk", "win", "team"]);
  expect(toggle({ sort: "recent", pinned: ["tab:one"], collapsed: [] })).toEqual({
    sort: "recent",
    pinned: ["tab:one", "project:p"],
    collapsed: [],
  });
  expect(host.invoke.mock.calls.map((c) => c[0])).toEqual([
    "host_git_info",
    "settings_session_state",
  ]);
});

it("opens only a matching active workspace and routes members to their accessible project", async () => {
  host.create = false;
  host.projects = [{ ...project, can_manage: false }];
  host.folders = { a: "/archive", o: "/foreign", w: "/workspace" };
  useProjectRepositoryStore.getState().clearCheckout("p");
  render(view());
  await find("Check file");
  expect(screen.queryByRole("button", { name: "Add project" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Project settings" })).toBeNull();
  fireEvent.click(button("Open workspace"));
  fireEvent.click(button("Open project"));
  expect(host.open.mock.calls).toEqual([
    ["/home/workbench?workspace=w"],
    ["/spaces/team/tasks?project=p&surface=tasks"],
  ]);
  expect(host.invoke.mock.calls[0]).toEqual([
    "host_git_info",
    { account: "alice", path: "/workspace" },
  ]);
});

it("keeps a project usable without a folder, and never silently grants one", () => {
  useProjectRepositoryStore.getState().clearCheckout("p");
  render(view());
  expect(screen.getByText("No linked checkout")).toBeTruthy();
  expect(button("Project settings")).toBeTruthy();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("rejects stale profile bindings, reference snapshots, another person's space, and mismatched spaces before reading anything", () => {
  host.profile = "moved";
  const { rerender } = render(view());
  expect(screen.getByText("Choose a Space")).toBeTruthy();
  host.profile = "desk";
  host.referenceOnly = true;
  rerender(view());
  host.referenceOnly = false;
  host.space = { id: "team", is_personal: true, owner_user_id: "other" };
  rerender(view());
  host.space.id = "foreign";
  rerender(view());
  expect(screen.queryByText("Example")).toBeNull();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("offers only an exact Git root and drops local actions when access is revoked", async () => {
  const scope = await actionKey(owner);
  host.disk.set(scope, { scripts: [command] });
  render(view());
  await find("Copy Build");
  host.invoke.mockResolvedValueOnce(git("/repo-parent")).mockRejectedValueOnce(Error("denied"));
  fireEvent.click(button("Copy Build"));
  await screen.findByText("Checkout unavailable");
  expect(host.copy).not.toHaveBeenCalled();
  expect(screen.queryByText("npm run build")).toBeNull();
  expect(screen.queryByText("/repo")).toBeNull();
  expect(host.invoke.mock.calls.map((c) => c[0])).toEqual([
    "host_git_info",
    "settings_session_state",
    "host_git_info",
    "host_git_info",
  ]);
});

it("imports t3.json only on request, reviews and saves one local command, and copies only after a click", async () => {
  render(view());
  fireEvent.click(await find("Check file"));
  fireEvent.click(await find("Review Build"));
  expect((screen.getByLabelText("Action command") as HTMLTextAreaElement).value).toBe(
    command.command,
  );
  expect(host.disk.size).toBe(0);
  expect(host.invoke).toHaveBeenCalledWith("project_read_file", {
    account: "alice",
    workspaceRoot: "/repo",
    path: "/repo/t3.json",
  });
  fireEvent.click(button("Save action"));
  await find("Copy Build");
  const scope = await actionKey(owner);
  expect(scope).not.toContain("/repo");
  expect(host.disk.get(scope)).toEqual({ scripts: [command] });
  expect(host.copy).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Review Build" })).toBeNull();
  fireEvent.click(button("Copy Build"));
  await waitFor(() => expect(host.copy).toHaveBeenCalledExactlyOnceWith(command.command));
  expect(host.invoke.mock.calls.map((c) => c[0])).toEqual([
    "host_git_info",
    "settings_session_state",
    "host_git_info",
    "project_read_file",
    "project_misty_json_read",
    "host_git_info",
    "settings_session_state",
    "settings_session_commit",
    "host_git_info",
  ]);
});

it("creates custom actions and rejects duplicate names and multi-line paste", async () => {
  const scope = await actionKey(owner);
  host.disk.set(scope, { scripts: [command] });
  render(view());
  fireEvent.click(await find("Add project action"));
  const field = (name: string, value: string) =>
    fireEvent.change(screen.getByLabelText("Action " + name), { target: { value } });
  field("name", "BUILD");
  field("command", "pnpm test");
  fireEvent.click(button("Save action"));
  expect(screen.getByRole("alert").textContent).toContain("already uses");
  field("name", "Test");
  field("command", "pnpm test\nnext");
  fireEvent.click(button("Save action"));
  expect(screen.getByRole("alert").textContent).toContain("single line");
  field("command", "pnpm test");
  fireEvent.click(button("Save action"));
  await find("Copy Test");
  expect(host.disk.get(scope)).toEqual({
    scripts: [command, { name: "Test", command: "pnpm test", icon: "play" }],
  });
  expect(host.copy).not.toHaveBeenCalled();
});

it("edits a saved command from its row menu and requires confirmation to delete it", async () => {
  const scope = await actionKey(owner);
  host.disk.set(scope, { scripts: [command] });
  render(view());
  const choose = async (name: string, item: string) => {
    fireEvent.keyDown(await find(name + " actions"), { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitem", { name: item }));
  };
  await choose("Build", "Edit action");
  fireEvent.change(screen.getByLabelText("Action name"), { target: { value: "Compile" } });
  fireEvent.click(button("Save action"));
  await find("Copy Compile");
  const edited = { scripts: [{ ...command, name: "Compile" }] };
  expect(host.disk.get(scope)).toEqual(edited);
  await choose("Compile", "Delete action");
  fireEvent.click(await find("Cancel"));
  expect(host.disk.get(scope)).toEqual(edited);
  await choose("Compile", "Delete action");
  fireEvent.click(await find("Delete"));
  await waitFor(() => expect(host.disk.get(scope)).toEqual({ scripts: [] }));
  expect(host.copy).not.toHaveBeenCalled();
});

it("does not expose credentials or accept truncated configuration from a checkout", async () => {
  render(view());
  await find("Check file");
  for (const config of [
    file([{ name: "unsafe", command: "export API_KEY=literal" }]),
    { ...file([{ name: "unsafe", command: "pnpm test" }]), truncated: true },
  ]) {
    host.invoke.mockResolvedValueOnce(git("/repo")).mockResolvedValueOnce(config);
    fireEvent.click(button("Check file"));
    await screen.findByText(/without embedded credentials/);
    expect(screen.queryByText("unsafe")).toBeNull();
    expect(host.disk.size).toBe(0);
  }
  expect(actionFrom({ ...command, command: "API_KEY=$KEY pnpm test" }).command).toBe(
    "API_KEY=$KEY pnpm test",
  );
});

it("discards an old file response when a checkout is replaced", async () => {
  render(view());
  await find("Check file");
  let finish!: (value: unknown) => void;
  host.invoke.mockResolvedValueOnce(git("/repo")).mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  fireEvent.click(button("Check file"));
  await waitFor(() =>
    expect(host.invoke).toHaveBeenCalledWith("project_read_file", expect.anything()),
  );
  act(() => useProjectRepositoryStore.getState().setCheckout("p", "/new"));
  await screen.findByText("/new");
  await act(async () => finish(file([command])));
  expect(screen.queryByText("npm run build")).toBeNull();
  expect(host.disk.size).toBe(0);
});

it("isolates each owner and checkout, rejecting stale concurrent edits", async () => {
  const scopes = await Promise.all(
    [
      owner,
      { ...owner, spaceId: "s2" },
      { ...owner, account: "b" },
      { ...owner, profile: "p2" },
      { ...owner, projectId: "p2" },
      { ...owner, root: "/repo2" },
    ].map(actionKey),
  );
  expect(new Set(scopes).size).toBe(6);
  const scope = scopes[0]!;
  host.disk.set(scope, { scripts: [command] });
  await expect(saveActions(scope, [], [], () => true)).rejects.toThrow("latest changes");
  await expect(saveActions(scope, [command], [], () => false)).rejects.toThrow("latest changes");
  const edited: ProjectAction = { ...command, name: "Compile" };
  expect(await saveActions(scope, [command], [edited], () => true)).toEqual([edited]);
  expect(await saveActions(scope, [edited], [], () => true)).toEqual([]);
  for (const invalid of [
    { icon: "javascript" },
    { command: "cmd\r" },
    { command: "a\u202Eb" },
    { name: " " },
  ])
    expect(() => actionFrom({ ...command, ...invalid })).toThrow();
});
