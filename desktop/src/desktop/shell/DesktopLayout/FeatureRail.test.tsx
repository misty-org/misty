import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeDeviceSettings, settleDeviceSettings } from "@/tests/fake_device_settings";

const native = vi.hoisted(() => ({
  current: undefined as unknown as ReturnType<typeof fakeDeviceSettings>,
}));
const shell = vi.hoisted(() => ({
  reveal: vi.fn(),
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
  revealDestination: vi.fn(),
}));

const owner = JSON.stringify(["me", "personal"]);
const before = "shell.rail-pins.v4";
const saved = "shell.rail-pins.v5";

/** Starts Misty again with what the last launch saved, and shows its rail. */
async function launch() {
  cleanup();
  vi.resetModules();
  const { FeatureRail } = await import("./FeatureRail");
  render(
    <FeatureRail
      mode="workbench"
      section="files"
      side="left"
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
  shell.shortcuts.clear();
});
afterEach(cleanup);

describe("the rail's order", () => {
  it("ends with Browser and Files for someone who never changed it", async () => {
    await launch();
    expect(shown()).toEqual([
      "work",
      "tasks",
      "hub",
      "chats",
      "library",
      "browser",
      "files",
      "more",
    ]);
  });

  it("adds Files for someone who removed Browser, and leaves Browser out", async () => {
    native.current.write(before, { [owner]: ["work", "tasks", "hub", "chats", "library"] });
    await launch();
    expect(shown()).toEqual(["work", "tasks", "hub", "chats", "library", "files", "more"]);
  });

  it("keeps someone's own pins and order, with Browser and Files last", async () => {
    native.current.write(before, { [owner]: ["library", "browser", "work", "own-page"] });
    await launch();
    expect(shown()).toEqual(["work", "library", "browser", "files", "more"]);
    await unpin("Work");
    expect(native.current.read(saved)).toEqual({
      [owner]: ["library", "own-page", "browser", "files"],
    });
  });

  it("adds Files once, so unpinning it lasts past the next launch", async () => {
    native.current.write(before, { [owner]: ["work", "browser", "library"] });
    await launch();
    expect(shown()).toEqual(["work", "library", "browser", "files", "more"]);
    await launch();
    expect(shown()).toEqual(["work", "library", "browser", "files", "more"]);
    await unpin("Files");
    await launch();
    expect(shown()).toEqual(["work", "library", "browser", "more"]);
  });

  it("adds only Files to a rail with everything removed", async () => {
    native.current.write(before, { [owner]: [] });
    await launch();
    expect(shown()).toEqual(["files", "more"]);
  });
});

it("opens Files from its rail button and its shortcut", async () => {
  await launch();
  const files = screen.getByRole("button", { name: "Files" });
  expect(files.getAttribute("aria-current")).toBe("page");
  fireEvent.click(files);
  expect(shell.reveal).toHaveBeenLastCalledWith("/files", expect.any(Function));
  shell.shortcuts.get("app.open_files")?.();
  expect(shell.reveal).toHaveBeenCalledTimes(2);
});
