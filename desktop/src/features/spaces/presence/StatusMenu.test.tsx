import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  TooltipProvider,
} from "@misty-ui/desktop";
import { useDoNotDisturb } from "@shared/lib/doNotDisturb";

type Mine = {
  chosen: "online" | "dnd" | "invisible";
  custom_text?: string;
  custom_emoji?: string;
  custom_expires_at?: string | null;
};

const status = vi.hoisted(() => ({
  presence: "online" as string,
  setMine: vi.fn(async (_next: unknown) => undefined),
  store: undefined as unknown as {
    setState(state: { mine: Mine }): void;
    getState(): { mine: Mine };
  },
}));

vi.mock("@features/spaces/presence", async () => {
  const { create } = await import("zustand");
  const store = create<{ mine: Mine; setMine(next: Mine): Promise<void> }>((set) => ({
    mine: { chosen: "online" },
    setMine: async (next) => {
      await status.setMine(next);
      set({ mine: next });
    },
  }));
  status.store = store as never;
  return { useMyPresence: () => status.presence, useStatusStore: store };
});

const {
  CustomStatusDialog,
  StatusSubmenu,
  useMyCustomStatus,
  useMyShownPresence,
  useStatusMirror,
} = await import("./StatusMenu");

function menu(onCustomStatus = vi.fn()) {
  render(
    <TooltipProvider>
      <DropdownMenu open modal={false}>
        <DropdownMenuTrigger>Profile</DropdownMenuTrigger>
        <DropdownMenuContent>
          <StatusSubmenu onCustomStatus={onCustomStatus} />
        </DropdownMenuContent>
      </DropdownMenu>
    </TooltipProvider>,
  );
  return onCustomStatus;
}

function openSubmenu(label: RegExp) {
  const trigger = screen.getByRole("menuitem", { name: label });
  fireEvent.keyDown(trigger, { key: "ArrowRight" });
  return screen.getAllByRole("menu").at(-1)!;
}

beforeEach(() => {
  status.presence = "online";
  status.setMine.mockReset();
  status.setMine.mockResolvedValue(undefined);
  status.store.setState({ mine: { chosen: "online" } });
  useDoNotDisturb.setState({ value: false } as never);
});
afterEach(cleanup);

describe("the status submenu", () => {
  it("names the shown status and switches to do not disturb", async () => {
    menu();
    const sub = openSubmenu(/Online/);
    fireEvent.click(within(sub).getByRole("menuitemradio", { name: /Do not disturb/ }));
    await act(async () => undefined);
    expect(status.setMine).toHaveBeenCalledWith({ chosen: "dnd" });
  });

  it("shows invisible as the person chose it, and idle as online", () => {
    status.store.setState({ mine: { chosen: "invisible" } });
    menu();
    expect(screen.getByRole("menuitem", { name: /Invisible/ })).toBeTruthy();
    cleanup();
    status.store.setState({ mine: { chosen: "online" } });
    status.presence = "idle";
    menu();
    const sub = openSubmenu(/Idle/);
    expect(
      within(sub)
        .getByRole("menuitemradio", { name: /Online/ })
        .getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("asks for a custom status once the menu has closed", () => {
    vi.useFakeTimers();
    const onCustom = menu();
    const sub = openSubmenu(/Online/);
    fireEvent.click(within(sub).getByRole("menuitem", { name: /Set custom status/ }));
    act(() => void vi.runAllTimers());
    expect(onCustom).toHaveBeenCalled();
    vi.useRealTimers();
  });

  it("clears a custom status", async () => {
    status.store.setState({ mine: { chosen: "online", custom_text: "Lunch", custom_emoji: "🍜" } });
    menu();
    const sub = openSubmenu(/Online/);
    expect(within(sub).getByRole("menuitem", { name: /Edit custom status/ })).toBeTruthy();
    fireEvent.click(within(sub).getByRole("menuitem", { name: /Clear custom status/ }));
    await act(async () => undefined);
    expect(status.setMine).toHaveBeenCalledWith({
      chosen: "online",
      custom_emoji: undefined,
      custom_text: undefined,
      custom_expires_at: null,
    });
  });

  it("says so when the status can't be changed", async () => {
    status.setMine.mockRejectedValue(new Error("offline"));
    menu();
    const sub = openSubmenu(/Online/);
    fireEvent.click(within(sub).getByRole("menuitemradio", { name: /Invisible/ }));
    await act(async () => undefined);
    expect(status.store.getState().mine.chosen).toBe("online");
  });
});

describe("the custom status dialog", () => {
  function dialog(onOpenChange = vi.fn()) {
    render(
      <TooltipProvider>
        <CustomStatusDialog open onOpenChange={onOpenChange} />
      </TooltipProvider>,
    );
    return onOpenChange;
  }

  it("saves what the person wrote, clearing after the time they picked", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-11-30T12:00:00Z"));
    const onOpenChange = dialog();
    fireEvent.change(screen.getByPlaceholderText("What's happening?"), {
      target: { value: "  In a meeting  " },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(status.setMine).toHaveBeenCalledWith({
      chosen: "online",
      custom_emoji: undefined,
      custom_text: "In a meeting",
      custom_expires_at: null,
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    vi.useRealTimers();
  });

  it("starts from the status already set, and stays open when saving fails", async () => {
    status.store.setState({ mine: { chosen: "dnd", custom_text: "Focus" } });
    status.setMine.mockRejectedValue(new Error("offline"));
    const onOpenChange = dialog();
    expect((screen.getByPlaceholderText("What's happening?") as HTMLInputElement).value).toBe(
      "Focus",
    );
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  it("closes on Cancel", () => {
    const onOpenChange = dialog();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

describe("status hooks", () => {
  it("reads the custom status and shows invisible over presence", () => {
    status.store.setState({
      mine: { chosen: "invisible", custom_emoji: "🌙", custom_text: "Away" },
    });
    expect(renderHook(() => useMyCustomStatus()).result.current).toBe("🌙 Away");
    expect(renderHook(() => useMyShownPresence()).result.current).toBe("invisible");
  });

  it("turns do not disturb on and off with the chosen status", () => {
    const set = vi.fn();
    useDoNotDisturb.setState({ value: false, set } as never);
    renderHook(() => useStatusMirror());
    act(() => status.store.setState({ mine: { chosen: "dnd" } }));
    expect(set).toHaveBeenCalledWith(true);
    useDoNotDisturb.setState({ value: true } as never);
    act(() => status.store.setState({ mine: { chosen: "dnd", custom_text: "Focus" } }));
    expect(set).toHaveBeenCalledTimes(1);
    act(() => status.store.setState({ mine: { chosen: "online" } }));
    expect(set).toHaveBeenLastCalledWith(false);
  });
});
