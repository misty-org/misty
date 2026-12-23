import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Account from "@/features/account";

const native = vi.hoisted(() => vi.fn());
const relay = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: native }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/account", async (original) => ({
  ...(await original<typeof Account>()),
  sendHostRequest: relay,
}));

import { useRemoteDevicesStore } from "@/features/account";
import { useSshHealthStore } from "@/features/editor";
import {
  addLocalRepository,
  getLocalRepositories,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { RemoteFolderDialog } from "./RemoteFolderDialog";
import { pickRemoteFolder } from "./remote_folder_pick";
import { bindWorkspaceFolder, getWorkspaceFolders } from "./workspace_folder";

const mac = {
  id: "mac",
  name: "Studio Mac",
  platform: "macos",
  online: true,
  remote_control: true,
  is_main: false,
  last_seen_at: "",
};
const probe = {
  remote: "box",
  target: "me@box",
  reachable: true,
  hostInstalled: false,
  canInstall: true,
  outdated: false,
  installSummary: "~/.misty/program",
};

// Kept by a version that gave a path here a computer to run on.
const scope = "place-test";
localStorage.setItem(
  "misty.device:shell.local-repositories.v1",
  JSON.stringify({
    [scope]: [
      { id: "repo-here", path: "/srv/here", executionHostId: "local" },
      { id: "repo-older", path: "/srv/site", executionHostId: "ssh:box" },
    ],
  }),
);

beforeEach(() => {
  native.mockReset();
  relay.mockReset();
  useRemoteDevicesStore.setState({ devices: [mac], loaded: true, load: async () => [mac] });
  useSshHealthStore.setState({ remotes: new Map() });
});
afterEach(cleanup);

it("sets up a server once the person agrees, then opens only the folder they choose", async () => {
  let ready = false;
  native.mockImplementation(async (command: string, args: { folder?: string }) => {
    if (command === "project_ssh_install_host") {
      ready = true;
      return { installed: true, running: true, message: "Ready." };
    }
    if (command === "project_ssh_probe") return probe;
    if (!ready) throw "host_not_ready: Set it up first.";
    if (command === "project_ssh_folders")
      return args.folder === "/home/me/site"
        ? { path: "/home/me/site", parent: "/home/me", git: true, folders: [], more: false }
        : {
            path: "/home/me",
            parent: "/home",
            git: false,
            folders: [{ name: "site", git: true }],
            more: false,
          };
    if (command === "project_ssh_allow_folder") return "/data/site";
  });
  render(<RemoteFolderDialog account="me" />);
  const picked = pickRemoteFolder({ title: "Pick", hostId: "ssh:box" });
  fireEvent.click(await screen.findByRole("button", { name: "Set up…" }));
  expect(native).not.toHaveBeenCalledWith("project_ssh_install_host", expect.anything());
  fireEvent.click(await screen.findByRole("button", { name: "Set up" }));
  fireEvent.click(await screen.findByText("site"));
  await screen.findByText("No folders inside this one.");
  fireEvent.click(screen.getByRole("button", { name: "Choose this folder" }));
  // The server answers with the folder's real place.
  await expect(picked).resolves.toBe("ssh:box:/data/site");
  const allowed = native.mock.calls.filter(([command]) => command === "project_ssh_allow_folder");
  expect(allowed).toEqual([[expect.anything(), { remote: "box", folder: "/home/me/site" }]]);
});

it("offers only the folders that a paired computer's owner opened there", async () => {
  relay.mockImplementation(async (_: string, op: string) =>
    op === "project.folders"
      ? {
          folders: [
            { path: "/work", name: "work", whole: true },
            { path: "/agent/run", name: "run", whole: false },
          ],
        }
      : {
          response: {
            kind: "dirEntries",
            data: [
              { name: "api", isDir: true, size: 0, mtimeMs: 0 },
              { name: "notes.md", isDir: false, size: 1, mtimeMs: 0 },
            ],
          },
        },
  );
  render(<RemoteFolderDialog account="me" />);
  const picked = pickRemoteFolder({ title: "Pick", hostId: "device:mac" });
  await screen.findByText("run");
  expect(
    screen.getByRole<HTMLButtonElement>("button", { name: "Choose this folder" }).disabled,
  ).toBe(true);
  fireEvent.click(screen.getByText("work"));
  fireEvent.click(await screen.findByText("api"));
  await screen.findByText("/work/api");
  expect(screen.queryByText("notes.md")).toBeNull();
  await waitFor(() =>
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Choose this folder" }).disabled,
    ).toBe(false),
  );
  fireEvent.click(screen.getByRole("button", { name: "Choose this folder" }));
  await expect(picked).resolves.toBe("device:mac:/work/api");
  expect(native).not.toHaveBeenCalledWith("host_git_info", expect.anything());
});

it("keeps a repository an older version set to run elsewhere on that computer", () => {
  const id = "local-00000000-0000-4000-8000-000000000001";
  bindWorkspaceFolder(scope, id, "/srv/site/app");
  expect(getWorkspaceFolders(scope)?.[id]).toBe("ssh:box:/srv/site/app");
  addLocalRepository(scope, { path: "ssh:box:/srv/here" });
  expect(getLocalRepositories(scope).map((repo) => [repo.path, repo.executionHostId])).toEqual([
    ["/srv/here", "local"],
    ["ssh:box:/srv/site", "ssh:box"],
    ["ssh:box:/srv/here", "ssh:box"],
  ]);
  // One added there doesn't move a folder with the same path here.
  bindWorkspaceFolder(scope, id, "/srv/here");
  expect(getWorkspaceFolders(scope)?.[id]).toBe("/srv/here");
});
