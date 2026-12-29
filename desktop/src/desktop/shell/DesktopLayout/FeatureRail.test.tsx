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
  useSpaceWindowStore: (select: (state: unknown) => unknown) =>
    select({ identity: { spaceId: "design" } }),
}));
vi.mock("@/features/spaces", () => ({
  spaceArtifactsPath: (id: string) => `/spaces/${id}/artifacts`,
}));
vi.mock("./SpaceSwitcher", () => ({
  SpaceSwitcher: () => <button>Switch Space, Design</button>,
}));
vi.mock("./bots/bot_chats", () => ({ useBotsCount: () => 2 }));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, run: () => void) => shell.shortcuts.set(id, run),
}));
vi.mock("./StatusActions", () => ({ useShellUnread: () => 0 }));
vi.mock("./use_shell_navigation", () => ({
  revealPage: shell.reveal,
  revealDestination: shell.revealDest,
}));

const owner = JSON.stringify(["me", "personal"]);
const oldest = "shell.rail-pins.v6";
const beforeGroups = "shell.rail-pins.v7";
const beforeBrowser = "shell.rail-pins.v8";
const beforeBots = "shell.rail-pins.v9";
const saved = "shell.rail-pins.v10";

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
  it("puts Build and personal pages first, Space pages next, and the Space switcher and Hub at the bottom", async () => {
    await launch();
    expect(shown()).toEqual([
      "work",
      "bots",
      "automations",
      "browser",
      "files",
      "calendar",
      "tasks",
      "chats",
      "library",
    ]);
    const buttons = screen.getAllByRole("button");
    expect(buttons[0]!.getAttribute("aria-label")).toBe("Build");
    expect(buttons.at(-2)!.textContent).toBe("Switch Space, Design");
    expect(buttons.at(-1)!.getAttribute("aria-label")).toBe("Hub");
    expect(screen.getByRole("button", { name: /Social/ })).toBeTruthy();
  });

  it("keeps someone's own pins and adds the new pages once", async () => {
    native.current.write(beforeGroups, { [owner]: ["library", "work", "tasks"] });
    await launch();
    expect(shown()).toEqual([
      "work",
      "bots",
      "automations",
      "browser",
      "files",
      "calendar",
      "tasks",
      "library",
      "more",
    ]);
    await unpin("Calendar");
    await launch();
    expect(shown()).toEqual([
      "work",
      "bots",
      "automations",
      "browser",
      "files",
      "tasks",
      "library",
      "more",
    ]);
  });

  it("still knows the oldest pins", async () => {
    native.current.write(oldest, { [owner]: ["work"] });
    await launch();
    expect(shown()).toEqual([
      "work",
      "bots",
      "automations",
      "browser",
      "files",
      "calendar",
      "more",
    ]);
  });

  it("brings Browser and Files back to pins from while they were gone", async () => {
    native.current.write(beforeBrowser, { [owner]: ["work", "hub"] });
    await launch();
    expect(shown()).toEqual(["work", "bots", "automations", "browser", "files", "more"]);
  });

  it("adds Bots and Automations to pins from before they had pages", async () => {
    native.current.write(beforeBots, { [owner]: ["work", "files"] });
    await launch();
    expect(shown()).toEqual(["work", "bots", "automations", "files", "more"]);
  });

  it("leaves out pinned pages that Misty no longer has", async () => {
    native.current.write(saved, { [owner]: ["work", "library", "editor", "journal"] });
    await launch();
    expect(shown()).toEqual(["work", "library", "more"]);
  });
});

it("opens Library in the Space of the window, and leaves Settings to the account", async () => {
  await launch();
  fireEvent.click(screen.getByRole("button", { name: "Library" }));
  expect(shell.reveal).toHaveBeenLastCalledWith("/spaces/design/artifacts", expect.any(Function));
  expect(screen.queryByRole("button", { name: "Settings" })).toBeNull();
});

it("opens a page from its rail button and marks the one in front", async () => {
  await launch();
  const hub = screen.getByRole("button", { name: "Hub" });
  expect(hub.getAttribute("aria-current")).toBe("page");
  fireEvent.click(hub);
  expect(shell.reveal).toHaveBeenLastCalledWith("/hub", expect.any(Function));
});
