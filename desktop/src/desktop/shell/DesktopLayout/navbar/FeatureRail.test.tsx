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
vi.mock("@/desktop/shell/DesktopLayout/inbox/InboxButton", () => ({
  InboxButton: () => <button aria-label="Inbox" />,
  InboxPopoverHost: () => null,
  useInboxState: () => ({ live: [], updateNotice: undefined, count: 0 }),
}));
vi.mock("@/desktop/shell/DesktopLayout/bottom-bar/NowPlayingButton", () => ({
  NowPlayingButton: () => <button aria-label="Nothing playing" />,
}));
vi.mock("@/features/voice", () => ({
  CallAudioControls: () => (
    <>
      <button aria-label="Mute" />
      <button aria-label="Deafen" />
    </>
  ),
}));
vi.mock("@/desktop/shell/DesktopLayout/bots/bot_chats", () => ({ useBotsCount: () => 2 }));
vi.mock("@/desktop/shell/DesktopLayout/workflows/workflows_waiting", () => ({
  useWorkflowsWaiting: () => [],
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, run: () => void) => shell.shortcuts.set(id, run),
  useShortcutLabel: () => "⌘K",
}));
vi.mock("@/desktop/shell/DesktopLayout/bottom-bar/StatusActions", () => ({
  useShellUnread: () => 0,
}));
vi.mock("./use_shell_navigation", () => ({
  revealPage: shell.reveal,
  revealDestination: shell.revealDest,
}));

const owner = JSON.stringify(["me", "personal"]);
const saved = "shell.rail-pins.v11";

async function launch() {
  cleanup();
  vi.resetModules();
  const { FeatureRail } = await import("./FeatureRail");
  render(
    <FeatureRail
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
  it("auto-hides Browser, Files and Calendar in More and keeps Search, Inbox and Hub customizable", async () => {
    await launch();
    expect(shown()).toEqual([
      "work",
      "bots",
      "office",
      "automations",
      "tasks",
      "chats",
      "library",
      "search",
      "inbox",
      "hub",
      "more",
    ]);
    const buttons = screen.getAllByRole("button");
    expect(buttons[0]!.getAttribute("aria-label")).toBe("Build");
    expect(buttons.at(-3)!.getAttribute("aria-label")).toBe("Nothing playing");
    expect(buttons.at(-2)!.getAttribute("aria-label")).toBe("Mute");
    expect(buttons.at(-1)!.getAttribute("aria-label")).toBe("Deafen");
    expect(screen.getByRole("button", { name: /Social/ })).toBeTruthy();
  });

  it("keeps someone's own pins", async () => {
    native.current.write(saved, { [owner]: ["library", "work", "calendar", "tasks"] });
    await launch();
    expect(shown()).toEqual(["work", "office", "calendar", "tasks", "library", "more"]);
    await unpin("Calendar");
    await launch();
    expect(shown()).toEqual(["work", "office", "tasks", "library", "more"]);
  });

  it("leaves out pinned pages that Misty no longer has", async () => {
    native.current.write(saved, { [owner]: ["work", "library", "editor", "journal"] });
    await launch();
    expect(shown()).toEqual(["work", "office", "library", "more"]);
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
