import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppFileRef } from "./space_app_files";

const state = vi.hoisted(() => ({
  user: { id: "u1", username: "ana", avatarVersion: 3 } as null | Record<string, unknown>,
  apps: [] as null | { app_id: string; version: string; permissions?: string[] }[],
  entry: undefined as undefined | Record<string, unknown>,
  runs: true,
  frame: null as null | Record<string, unknown>,
  handlerOptions: null as null | Record<string, any>,
  picker: null as null | Record<string, any>,
}));
const notify = vi.fn();
const viewing = vi.fn();
const leaving = vi.fn();
const getArtifact = vi.fn();
const navigateTo = vi.fn();

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: (...args: unknown[]) => notify(...args),
}));
vi.mock("react-router-dom", async (original) => ({
  ...(await original<object>()),
  useNavigate: () => navigateTo,
}));
vi.mock("@/features/spaces/list/create_spaces_realtime_actions", () => ({
  setViewingPlace: (...args: unknown[]) => viewing(...args),
  leaveViewingPlace: (...args: unknown[]) => leaving(...args),
}));
vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: { get: (...args: unknown[]) => getArtifact(...args) },
}));
vi.mock("@/features/spaces/artifacts/ArtifactPickerDialog", () => ({
  ArtifactPickerDialog: (props: Record<string, unknown>) => {
    state.picker = props;
    return <div>Picker {String(props.title)}</div>;
  },
}));
vi.mock("./artifact_app_files", () => ({
  artifactFileRef: (artifact: { id: string; name: string }) => ({
    id: artifact.id,
    name: artifact.name,
  }),
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: state.user }) }));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewTitle: vi.fn() }));
vi.mock("./SpaceAppFrame", () => ({
  SpaceAppFrame: (props: Record<string, unknown>) => {
    state.frame = props;
    return <div>Frame of {String(props.appName)}</div>;
  },
}));
vi.mock("./space_app_handlers", () => ({
  createSpaceAppHandlers: (options: Record<string, unknown>) => {
    state.handlerOptions = options;
    return { call: vi.fn(), subscribe: vi.fn() };
  },
}));
vi.mock("./theme_source", () => ({ themeSource: { get: vi.fn(), subscribe: vi.fn() } }));
vi.mock("./third_party_apps", () => ({
  appEntry: () => state.entry,
  catalogSource: (entry: { url: string }) => ({ url: entry.url, sha256: "x" }),
  runsHere: () => state.runs,
}));
vi.mock("./use_installed_apps", () => ({ useInstalledApps: () => ({ apps: state.apps }) }));
vi.mock("@/features/spaces/roles/use_space_roles", () => ({
  spaceCan: (space: { role: string }) => space.role === "owner",
}));

import { useWorkspaceViewTitle } from "@/features/app-windows";
import { SpaceAppPage } from "./SpaceAppPage";

const space = { id: "s1", name: "Harbor", role: "owner" } as never;

function page(path = "/spaces/s1/app/sketch") {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <SpaceAppPage space={space} appId="sketch" workspaceTabId="tab-1" />
    </MemoryRouter>,
  );
}

function handlers() {
  const make = state.frame!.makeHandlers as (manifest: { permissions: string[] }) => unknown;
  make({ permissions: ["files"] });
  return state.handlerOptions!;
}

beforeEach(() => {
  state.user = { id: "u1", username: "ana", avatarVersion: 3 };
  state.apps = [{ app_id: "sketch", version: "2.0.0", permissions: ["files"] }];
  state.entry = { name: "Sketch", url: "https://x/a.zip" };
  state.runs = true;
  state.frame = null;
  state.handlerOptions = null;
  state.picker = null;
  notify.mockReset();
  viewing.mockReset();
  leaving.mockReset();
  getArtifact.mockReset();
  navigateTo.mockReset();
});

afterEach(cleanup);

describe("SpaceAppPage", () => {
  it("tells the Space where the person is while the app is open", () => {
    const { unmount } = page();
    expect(viewing).toHaveBeenCalledWith({ spaceId: "s1", place: "app", itemId: "sketch" });
    unmount();
    expect(leaving).toHaveBeenCalledWith("app", "sketch");
  });

  it("shows nothing while signed out", () => {
    state.user = null;
    const { container } = page();
    expect(container.textContent).toBe("");
  });

  it("says the app isn't on this computer", () => {
    state.apps = [];
    page();
    expect(screen.getByText("This app isn’t on this computer")).toBeTruthy();
  });

  it("says the app isn't made for this computer", () => {
    state.runs = false;
    page();
    expect(
      screen.getByText("Sketch isn't made for this computer. It opens on the others it lists."),
    ).toBeTruthy();
  });

  it("runs the installed app with its version, approvals and source, named in its tab", () => {
    page();
    expect(screen.getByText("Frame of Sketch")).toBeTruthy();
    expect(state.frame).toMatchObject({
      spaceId: "s1",
      appId: "sketch",
      version: "2.0.0",
      approved: ["files"],
      source: { url: "https://x/a.zip", sha256: "x" },
    });
    expect(useWorkspaceViewTitle).toHaveBeenCalledWith("tab-1", "Sketch");
  });

  it("hands the app the Space, the person and their role", () => {
    page();
    const options = handlers();
    expect(options).toMatchObject({
      appId: "sketch",
      appName: "Sketch",
      me: { user_id: "u1", name: "ana", role: "owner", avatar_version: 3 },
      permissions: ["files"],
    });
    expect(options.space.name).toBe("Harbor");
    expect(options.space.isMod).toBe(true);
    expect(options.route.get()).toEqual({ path: "/", params: {} });
    const seen: unknown[] = [];
    options.route.subscribe((route: unknown) => seen.push(route));
    options.navigate({ path: "/table", params: { id: "t1" } }, true);
    expect(options.route.get()).toEqual({ path: "/table", params: { id: "t1" } });
    expect(seen).toEqual([{ path: "/table", params: { id: "t1" } }]);
    expect(navigateTo).not.toHaveBeenCalled();
  });

  it("lets the app pick artifacts through Misty's picker", async () => {
    page();
    const options = handlers();
    let picked: Promise<AppFileRef[]> = Promise.resolve([]);
    act(() => {
      picked = options.files.pickFiles({ accept: ["image/*"], multiple: true });
    });
    expect(await screen.findByText("Picker Open in Sketch")).toBeTruthy();
    expect(state.picker).toMatchObject({ spaceId: "s1", accept: ["image/*"], multiple: true });
    act(() => state.picker!.onPick([{ id: "a1", name: "one.png" }]));
    await expect(picked).resolves.toEqual([{ id: "a1", name: "one.png" }]);
    await waitFor(() => expect(screen.queryByText("Picker Open in Sketch")).toBeNull());
  });

  it("answers an earlier pick with nothing when a new one starts, and nothing on cancel", async () => {
    page();
    const options = handlers();
    let first: Promise<AppFileRef[]> = Promise.resolve([]);
    let second: Promise<AppFileRef[]> = Promise.resolve([]);
    act(() => {
      first = options.files.pickFiles({ accept: [], multiple: false });
    });
    act(() => {
      second = options.files.pickFiles({ accept: [], multiple: false });
    });
    await expect(first).resolves.toEqual([]);
    act(() => state.picker!.onCancel());
    await expect(second).resolves.toEqual([]);
  });

  it("hands the file it was opened with first, once", async () => {
    getArtifact.mockResolvedValue({ id: "f9", name: "plan.pdf" });
    page("/spaces/s1/app/sketch?file=f9");
    const options = handlers();
    expect(options.route.get()).toEqual({ path: "/", params: { file: "f9" } });
    await expect(options.files.pickFiles({ accept: [], multiple: false })).resolves.toEqual([
      { id: "f9", name: "plan.pdf" },
    ]);
    expect(getArtifact).toHaveBeenCalledWith("s1", "f9");
    act(() => {
      void options.files.pickFiles({ accept: [], multiple: false });
    });
    expect(await screen.findByText("Picker Open in Sketch")).toBeTruthy();
    expect(getArtifact).toHaveBeenCalledTimes(1);
  });

  it("falls back to the picker when the file it was opened with can't be read", async () => {
    getArtifact.mockRejectedValue(new Error("gone"));
    page("/spaces/s1/app/sketch?file=f9");
    const options = handlers();
    act(() => {
      void options.files.pickFiles({ accept: [], multiple: false });
    });
    expect(await screen.findByText("Picker Open in Sketch")).toBeTruthy();
  });

  it("says how a file the app saved was kept", () => {
    page();
    const { saved } = handlers().files;
    saved({ name: "a.png" }, "kept");
    saved({ name: "b.png" }, "version");
    saved({ name: "c.png" }, "new");
    expect(notify.mock.calls.map(([notice]) => notice.message)).toEqual([
      "Someone else saved this file meanwhile, so yours is kept as a.png",
      "Saved a new version of b.png",
      "Saved c.png to artifacts",
    ]);
  });

  it("falls back to the app's id when the registry doesn't list it", () => {
    state.entry = undefined;
    page();
    expect(screen.getByText("Frame of sketch")).toBeTruthy();
    expect(state.frame!.source).toBeUndefined();
  });

  it("shows a placeholder while the installed apps load", () => {
    state.apps = null;
    page();
    expect(screen.queryByText(/Frame of/)).toBeNull();
    expect(screen.queryByText("This app isn’t on this computer")).toBeNull();
  });
});
