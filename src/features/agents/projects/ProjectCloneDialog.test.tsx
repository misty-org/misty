import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const host = vi.hoisted(() => ({
  status: { git: true, gh: true, ghSignedIn: true, reachesRepo: true } as Record<string, boolean>,
  tools: [] as Array<{ id: string }>,
  parent: "/Users/me/code" as string | null,
  platform: "windows",
  calls: [] as Array<[string, Record<string, unknown>]>,
  fail: {} as Record<string, string>,
  hold: {} as Record<string, Promise<unknown> | undefined>,
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    host.calls.push([command, args]);
    if (host.hold[command]) await host.hold[command];
    if (host.fail[command]) throw new Error(host.fail[command]);
    switch (command) {
      case "git_status":
        return host.status;
      case "tools_list":
        return host.tools;
      case "project_parent_pick":
        return host.parent;
      case "project_clone":
        return `${args.parentDir}/web`;
      case "project_clone_set":
        return args.path;
      default:
        return undefined;
    }
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, handler);
    return () => host.listeners.delete(name);
  }),
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/shared/platform/os", async (original) => ({
  ...(await original<object>()),
  platform: () => host.platform,
}));

import { ProjectCloneDialog } from "./ProjectCloneDialog";
import type { ChatProject } from "./chat_projects";

const web: ChatProject = {
  id: "p1",
  spaceId: "s1",
  name: "Website",
  key: "WEB",
  repo: "misty-org/web",
  clone: null,
};

const sent = (command: string) => host.calls.filter(([name]) => name === command);

function show(project = web) {
  const onCloned = vi.fn();
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <ProjectCloneDialog project={project} onClose={onClose} onCloned={onCloned} />
    </TooltipProvider>,
  );
  return { onCloned, onClose };
}

beforeEach(() => {
  host.status = { git: true, gh: true, ghSignedIn: true, reachesRepo: true };
  host.tools = [];
  host.parent = "/Users/me/code";
  host.platform = "windows";
  host.calls.length = 0;
  host.fail = {};
  host.hold = {};
  host.listeners.clear();
});

afterEach(cleanup);

describe("cloning a Project's repository the first time", () => {
  it("clones into the folder the person picks", async () => {
    const { onCloned } = show();
    expect(
      await screen.findByText("Choose where to keep your copy of misty-org/web on this computer."),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() =>
      expect(onCloned).toHaveBeenCalledWith({ ...web, clone: "/Users/me/code/web" }),
    );
    expect(sent("project_clone")[0]![1]).toEqual({
      spaceId: "s1",
      projectId: "p1",
      repo: "misty-org/web",
      parentDir: "/Users/me/code",
    });
  });

  it("uses a clone the person already has", async () => {
    host.parent = "/Users/me/web";
    const { onCloned } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Use a clone I have" }));
    await waitFor(() => expect(onCloned).toHaveBeenCalledWith({ ...web, clone: "/Users/me/web" }));
  });

  it("says why a clone failed and lets the person pick again", async () => {
    host.fail.project_clone = "Folder isn't empty";
    const { onCloned } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Choose folder" }));
    expect(await screen.findByText("Folder isn't empty")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose folder" })).toBeTruthy();
    expect(onCloned).not.toHaveBeenCalled();
  });

  it("offers Git from the registry when it's missing", async () => {
    host.status = { git: false, gh: false, ghSignedIn: false, reachesRepo: false };
    host.tools = [{ id: "git" }];
    show();
    expect(
      await screen.findByText("Git isn't on this computer yet. Get it to clone misty-org/web."),
    ).toBeTruthy();
    host.status = { git: true, gh: true, ghSignedIn: true, reachesRepo: true };
    fireEvent.click(screen.getByRole("button", { name: "Get Git" }));
    await waitFor(() => expect(sent("tool_install")[0]![1]).toEqual({ id: "git" }));
    expect(await screen.findByText(/Choose where to keep your copy/)).toBeTruthy();
  });

  it("asks to install Git by hand where there is no way to get it", async () => {
    host.status = { git: false, gh: false, ghSignedIn: false, reachesRepo: false };
    show();
    expect(
      await screen.findByText("Git isn't on this computer yet. Install it, then try again."),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(sent("git_status")).toHaveLength(2));
  });

  it("gets the system's Git on a Mac", async () => {
    host.platform = "macos";
    host.status = { git: false, gh: false, ghSignedIn: false, reachesRepo: false };
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Get Git" }));
    await waitFor(() => expect(sent("git_install_system")).toHaveLength(1));
  });

  it("gets GitHub CLI when git can't reach a private repository, showing its progress", async () => {
    host.status = { git: true, gh: false, ghSignedIn: false, reachesRepo: false };
    let finish = () => undefined as void;
    host.hold.tool_install = new Promise<void>((resolve) => (finish = resolve));
    show();
    expect(await screen.findByText(/Get GitHub CLI to sign in to GitHub/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Get GitHub CLI" }));
    await waitFor(() => expect(host.listeners.has("misty://tools-install")).toBe(true));
    act(() =>
      host.listeners.get("misty://tools-install")!({
        payload: { id: "gh", received: 50, total: 100 },
      }),
    );
    expect(await screen.findByLabelText("Getting GitHub CLI")).toBeTruthy();
    finish();
    await waitFor(() => expect(sent("git_status")).toHaveLength(2));
  });

  it("signs in to GitHub, showing the code to enter", async () => {
    host.status = { git: true, gh: true, ghSignedIn: false, reachesRepo: false };
    let finish = () => undefined as void;
    host.hold.gh_sign_in = new Promise<void>((resolve) => (finish = resolve));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Sign in to GitHub" }));
    await waitFor(() => expect(host.listeners.size).toBeGreaterThan(0));
    act(() =>
      host.listeners.get("misty://gh-sign-in")!({ payload: { phase: "code", code: "ABCD-1234" } }),
    );
    expect(
      await screen.findByText("Enter ABCD-1234 on GitHub's page to finish signing in."),
    ).toBeTruthy();
    finish();
    await waitFor(() => expect(sent("git_status")).toHaveLength(2));
  });

  it("says when the GitHub account can't reach the repository", async () => {
    host.status = { git: true, gh: true, ghSignedIn: true, reachesRepo: false };
    show();
    expect(
      await screen.findByText(/can't reach misty-org\/web\. Ask its owner for access/),
    ).toBeTruthy();
  });

  it("asks for a folder for a Project with no repository", async () => {
    host.parent = "/Users/me/notes";
    const { onCloned } = show({ ...web, repo: "" });
    expect(screen.getByText("Choose Website's folder")).toBeTruthy();
    expect(screen.getByText(/has no GitHub repository/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() =>
      expect(onCloned).toHaveBeenCalledWith({ ...web, repo: "", clone: "/Users/me/notes" }),
    );
    expect(sent("git_status")).toHaveLength(0);
  });

  it("closes on Cancel", async () => {
    const { onClose } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
  });
});
