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
const beforeCalendar = "shell.rail-pins.v6";
const saved = "shell.rail-pins.v7";

/** Starts Misty again with what the last launch saved, and shows its rail. */
async function launch() {
  cleanup();
  vi.resetModules();
  const { FeatureRail } = await import("./FeatureRail");
  render(
    <FeatureRail
      mode="workbench"
      section="hub"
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
  shell.revealDest.mockClear();
  shell.shortcuts.clear();
});
afterEach(cleanup);

describe("the rail's order", () => {
  it("starts with every page, Calendar and Memory beside Tasks", async () => {
    await launch();
    expect(shown()).toEqual([
      "work",
      "tasks",
      "calendar",
      "memory",
      "hub",
      "chats",
      "library",
      "more",
    ]);
  });

  it("keeps someone's own pins and adds Calendar and Memory once", async () => {
    native.current.write(beforeCalendar, { [owner]: ["work", "tasks", "library"] });
    await launch();
    expect(shown()).toEqual(["work", "tasks", "calendar", "memory", "library", "more"]);
    await unpin("Memory");
    await launch();
    expect(shown()).toEqual(["work", "tasks", "calendar", "library", "more"]);
  });

  it("leaves out pinned pages that Misty no longer has", async () => {
    native.current.write(saved, { [owner]: ["work", "editor", "library", "browser", "files"] });
    await launch();
    expect(shown()).toEqual(["work", "library", "more"]);
  });
});

it("opens a page from its rail button and marks the one in front", async () => {
  await launch();
  const hub = screen.getByRole("button", { name: "Hub" });
  expect(hub.getAttribute("aria-current")).toBe("page");
  fireEvent.click(hub);
  expect(shell.reveal).toHaveBeenLastCalledWith("/hub", expect.any(Function));
});
