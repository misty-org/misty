import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeDeviceSettings, settleDeviceSettings } from "@/tests/fake_device_settings";

const native = vi.hoisted(() => ({
  current: undefined as unknown as ReturnType<typeof fakeDeviceSettings>,
}));
const shell = vi.hoisted(() => ({
  reveal: vi.fn(),
  revealDest: vi.fn(),
  shortcuts: new Map<string, () => void>(),
}));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: (command: string, args?: Record<string, unknown>) => native.current.invoke(command, args),
}));
vi.mock("@/features/agents", () => ({ useAgentAccountId: () => "me" }));
vi.mock("@/features/app-windows", async () => ({
  ...(await import("@/features/app-windows/tabs/route_surface")),
  useProfileWindowStore: () => ({ profile: { id: "personal" }, windowId: "one" }),
}));
vi.mock("@/features/spaces", () => ({
  spaceArtifactsPath: (id: string) => `/spaces/${id}/artifacts`,
  useSpacesStore: (select: (state: { spaces: never[] }) => unknown) => select({ spaces: [] }),
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, run: () => void) => shell.shortcuts.set(id, run),
}));
vi.mock("./StatusActions", () => ({ useShellUnread: () => 0 }));
vi.mock("./page_space_context", () => ({ usePageSpaceContext: () => ({}) }));
vi.mock("./use_shell_navigation", () => ({
  revealPage: shell.reveal,
  revealDestination: shell.revealDest,
}));

const owner = JSON.stringify(["me", "personal"]);
const beforeFiles = "shell.rail-pins.v4";
const beforeEditor = "shell.rail-pins.v5";
const saved = "shell.rail-pins.v7";

/** Starts Misty again with what the last launch saved, and shows its rail. */
async function launch(activeWorkspaceId?: string) {
  cleanup();
  vi.resetModules();
  const { FeatureRail } = await import("./FeatureRail");
  render(
    <FeatureRail
      mode="workbench"
      section="files"
      side="left"
      activeWorkspaceId={activeWorkspaceId}
      openSurface={vi.fn()}
      onOpen={vi.fn()}
      autoHide={{ enabled: false, setEnabled: vi.fn() }}
    />,
  );
  await act(settleDeviceSettings);
}

const shown = () =>
  [...document.querySelectorAll("[data-app-rail-item]")].map((item) =>
    item.getAttribute("data-app-rail-item"),
  );

async function unpin(label: string) {
  fireEvent.contextMenu(screen.getByRole("button", { name: label }));
  fireEvent.click(await screen.findByRole("menuitem", { name: `Unpin ${label}` }));
  await act(settleDeviceSettings);
}

beforeEach(() => {
  localStorage.clear();
  native.current = fakeDeviceSettings();
  shell.reveal.mockClear();
  shell.revealDest.mockClear();
  shell.shortcuts.clear();
});
afterEach(cleanup);

describe("the rail's order", () => {
  it("puts Editor right next to Work and Calendar/Memory beside Tasks, ending with Browser and Files by default", async () => {
    await launch();
    expect(shown()).toEqual([
      "work",
      "editor",
      "tasks",
      "calendar",
      "memory",
      "hub",
      "chats",
      "library",
      "browser",
      "files",
      "more",
    ]);
  });

  it("adds Editor, Calendar, Memory and Files for someone who removed Browser on v4, leaving Browser out", async () => {
    native.current.write(beforeFiles, { [owner]: ["work", "tasks", "hub", "chats", "library"] });
    await launch();
    expect(shown()).toEqual([
      "work",
      "editor",
      "tasks",
      "calendar",
      "memory",
      "hub",
      "chats",
      "library",
      "files",
      "more",
    ]);
  });

  it("keeps someone's own v5 pins and adds Editor, Calendar and Memory", async () => {
    native.current.write(beforeEditor, { [owner]: ["library", "browser", "work", "own-page"] });
    await launch();
    expect(shown()).toEqual(["work", "editor", "calendar", "memory", "library", "browser", "more"]);
    await unpin("Work");
    expect(native.current.read(saved)).toEqual({
      [owner]: ["library", "browser", "editor", "own-page", "calendar", "memory"],
    });
  });

  it("adds Editor once, so unpinning it lasts past the next launch", async () => {
    native.current.write(beforeEditor, { [owner]: ["work", "browser", "library", "files"] });
    await launch();
    expect(shown()).toEqual([
      "work",
      "editor",
      "calendar",
      "memory",
      "library",
      "browser",
      "files",
      "more",
    ]);
    await unpin("Editor");
    await launch();
    expect(shown()).toEqual(["work", "calendar", "memory", "library", "browser", "files", "more"]);
  });
});

it("opens Files and Editor from their rail buttons and shortcuts", async () => {
  await launch();
  const files = screen.getByRole("button", { name: "Files" });
  expect(files.getAttribute("aria-current")).toBe("page");
  fireEvent.click(files);
  expect(shell.reveal).toHaveBeenLastCalledWith("/files", expect.any(Function));
  shell.shortcuts.get("app.open_files")?.();
  expect(shell.reveal).toHaveBeenCalledTimes(2);

  const editor = screen.getByRole("button", { name: "Editor" });
  fireEvent.click(editor);
  expect(shell.reveal).toHaveBeenLastCalledWith("/editor", expect.any(Function));
  shell.shortcuts.get("app.open_editor")?.();
  expect(shell.reveal).toHaveBeenCalledTimes(4);
});

it("carries the active workspace into Editor when switching from Work", async () => {
  await launch("local-11111111-1111-1111-1111-111111111111");
  fireEvent.click(screen.getByRole("button", { name: "Editor" }));
  expect(shell.revealDest).toHaveBeenLastCalledWith(
    "/editor?workspace=local-11111111-1111-1111-1111-111111111111",
    expect.any(Function),
  );
});
