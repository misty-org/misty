import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, render, fireEvent, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { invokeShortcutCommand, dispatchShortcutEvent } from "@/features/shortcuts";
import { BottomBarModeContext } from "./bottom_bar_open_context";
import { showFloatingTerminal } from "./floating_terminal_open";
import { FloatingTerminalStatus, HiddenFloatingTerminal } from "./FloatingTerminalStatus";

const state = vi.hoisted(() => ({
  id: "alpha",
  blocked: 0,
  mode: vi.fn(),
  showShells: vi.fn(),
  suspend: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  ModeTerminal: ({ scope, floating }: { scope: string; floating?: boolean }) => (
    <div data-testid={floating ? "attached" : "dedicated"}>{scope}</div>
  ),
  useModeTerminalTabs: () => ({
    showShells: state.showShells,
    tabs: [{ id: "local", waiting: state.blocked }],
  }),
}));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: (select: (s: unknown) => unknown) =>
    select({ identity: { spaceId: state.id } }),
  setBrowserWebviewsSuspended: state.suspend,
}));
vi.mock("@/features/spaces", () => ({ useWindowSpace: () => ({ id: state.id }) }));
vi.mock("@/features/settings", () => {
  const getState = () => ({ shortcuts: null });
  return {
    useSettingsStore: Object.assign((pick: (value: unknown) => unknown) => pick(getState()), {
      getState,
    }),
    settingsBoolean: () => true,
  };
});
vi.mock("./shell_modes", () => ({
  useNavigationOwner: () => ({ account: "owner", profile: "one", windowId: "main" }),
  navigationKey: (...parts: string[]) => parts.join("-"),
  globalScopeKey: (a: string, p: string, w: string) => [a, p, w, state.id].join("-"),
}));

function status(mode: "workbench" | "terminal" | "humans" = "workbench") {
  return (
    <TooltipProvider>
      <BottomBarModeContext.Provider value={{ mode, openSurface: state.mode }}>
        <FloatingTerminalStatus />
      </BottomBarModeContext.Provider>
    </TooltipProvider>
  );
}

beforeEach(() => {
  state.id = "alpha";
  state.blocked = 0;
  vi.clearAllMocks();
});
afterEach(cleanup);

it("shows newly opened local shells only in the requested Workbench window", async () => {
  render(status());
  act(() => showFloatingTerminal.run("owner-one-main-beta"));
  expect(screen.queryByTestId("attached")).toBeNull();
  act(() => showFloatingTerminal.run("owner-one-main-alpha"));
  await screen.findByTestId("attached");
  act(() => showFloatingTerminal.run("owner-one-main-alpha"));
  expect(screen.getByTestId("attached")).toBeTruthy();
});

it("opens the scoped terminal on click and closes it before changing mode", async () => {
  render(status());
  expect(screen.queryByTestId("attached")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show floating terminal" }));
  expect((await screen.findByTestId("attached")).textContent).toBe("owner-one-main-alpha");
  expect(state.suspend).toHaveBeenCalledWith(true, "floating-terminal");
  fireEvent.click(screen.getByRole("button", { name: "Open in Terminal mode" }));
  expect(state.showShells).toHaveBeenCalledBefore(state.mode);
  expect(state.mode).toHaveBeenCalledWith("terminal");
  expect(screen.queryByTestId("attached")).toBeNull();
  expect(state.suspend).toHaveBeenLastCalledWith(false, "floating-terminal");
});

it("shows waiting activity and never moves a shell to a different Space", async () => {
  state.blocked = 1;
  const { rerender } = render(status());
  fireEvent.click(screen.getByRole("button", { name: "Show floating terminal, 1 waiting" }));
  await screen.findByTestId("attached");
  state.id = "beta";
  rerender(status());
  expect(screen.queryByTestId("attached")).toBeNull();
  rerender(status("humans"));
  expect(screen.getByRole("button", { name: "Show floating terminal, 1 waiting" })).toBeTruthy();
  rerender(status("terminal"));
  expect(screen.queryByRole("button")).toBeNull();
});

it("counts waiting panes even when they share one terminal tab", () => {
  state.blocked = 2;
  render(status());
  expect(screen.getByRole("button", { name: "Show floating terminal, 2 waiting" })).toBeTruthy();
});

it("keeps keyboard access with the whole footer hidden outside Shell mode", async () => {
  const view = render(
    <BottomBarModeContext.Provider value={{ mode: "workbench", openSurface: state.mode }}>
      <HiddenFloatingTerminal statusVisible={false} />
    </BottomBarModeContext.Provider>,
  );
  expect(screen.queryByRole("button")).toBeNull();
  act(() => {
    expect(invokeShortcutCommand("workspace.maximize_floating_terminal")).toBe(true);
  });
  expect(await screen.findByRole("button", { name: "Restore floating terminal" })).toBeTruthy();
  act(() => {
    invokeShortcutCommand("workspace.maximize_floating_terminal");
  });
  expect(await screen.findByRole("button", { name: "Maximize floating terminal" })).toBeTruthy();
  act(() => {
    invokeShortcutCommand("workspace.floating_terminal");
  });
  expect(screen.queryByTestId("attached")).toBeNull();
  view.rerender(status("terminal"));
  expect(invokeShortcutCommand("workspace.floating_terminal")).toBe(false);
});

it("matches the physical Option+A key even in terminal input", async () => {
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
  try {
    render(status());
    const event = new KeyboardEvent("keydown", {
      key: "å",
      code: "KeyA",
      metaKey: true,
      altKey: true,
      cancelable: true,
    });
    act(() => {
      expect(dispatchShortcutEvent(event, true)).toBe(true);
    });
    expect(event.defaultPrevented).toBe(true);
    expect((await screen.findByTestId("attached")).textContent).toBe("owner-one-main-alpha");
  } finally {
    vi.restoreAllMocks();
  }
});

it("keeps a detached button when the footer is hidden, without moving it into another Space", async () => {
  state.id = "detached";
  const view = render(status());
  const button = () => screen.getByRole("button", { name: "Show floating terminal" });
  const location = () =>
    button().closest<HTMLElement>("[data-floating-terminal-toggle]")?.dataset
      .floatingTerminalToggle;
  expect(location()).toBe("status-bar");
  fireEvent.contextMenu(button());
  fireEvent.click(await screen.findByRole("menuitem", { name: "Move to floating button" }));
  expect(location()).toBe("floating");
  state.id = "other";
  view.rerender(status());
  expect(location()).toBe("status-bar");
  state.id = "detached";
  view.rerender(
    <TooltipProvider>
      <BottomBarModeContext.Provider value={{ mode: "workbench", openSurface: state.mode }}>
        <HiddenFloatingTerminal statusVisible={false} />
      </BottomBarModeContext.Provider>
    </TooltipProvider>,
  );
  expect(location()).toBe("floating");
  fireEvent.click(button());
  expect((await screen.findByTestId("attached")).textContent).toBe("owner-one-main-detached");
});
