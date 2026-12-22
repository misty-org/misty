import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
  Dialog,
  DialogContent,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverTrigger,
  TooltipProvider,
} from "@misty/ui";
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { apiMocks, resizeMocks, xtermMocks } from "./terminal_view.fixture";
import { TerminalView } from "./TerminalView";
import { clearTerminalSessionState, receiveTerminalOutput } from "./sessions";

const id = "tui-" + crypto.randomUUID();
function Viewer() {
  return <TerminalView id={id} cwd="" modeScope="space" attachOnly focused onCloseTab={() => {}} />;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame"] });
  vi.stubGlobal("ResizeObserver", resizeMocks.FakeResizeObserver);
  xtermMocks.instances.length = 0;
  resizeMocks.callbacks.length = 0;
  vi.clearAllMocks();
});

afterEach(async () => {
  cleanup();
  await Promise.resolve();
  clearTerminalSessionState(id);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function show(cols: number) {
  const view = render(<Viewer />);
  await act(async () => {});
  const term = xtermMocks.instances.at(-1)!;
  xtermMocks.fits.at(-1)!.fit.mockImplementation(() => term.resize(cols, 24));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(350);
  });
  const resize = resizeMocks.callbacks.at(-1)!;
  term.openedWith!.getClientRects = () => ({ length: 1 }) as DOMRectList;
  return { ...view, term, resize: () => resize([], {} as ResizeObserver) };
}

it("keeps both Herdr screens live, moving keys, focus and size only on transfer", async () => {
  const a = await show(90);
  const b = await show(132);
  expect(a.term.focus).toHaveBeenCalledOnce();
  expect(b.term.focus).not.toHaveBeenCalled();
  expect(b.term.options.disableStdin).toBe(true);
  const wheel = new WheelEvent("wheel", { deltaY: 1 });
  a.term.modes.mouseTrackingMode = b.term.modes.mouseTrackingMode = "any";
  expect(a.term.wheelHandler!(wheel)).toBe(true);
  expect(b.term.wheelHandler!(wheel)).toBe(false);
  expect(b.term.cols).toBe(90);
  receiveTerminalOutput([{ id, data: "first" }]);
  expect(a.term.writes).toEqual(["first"]);
  expect(b.term.writes).toEqual(["first"]);
  apiMocks.resize.mockClear();
  await act(async () => {
    a.term.emitData("A");
    b.term.emitData("ignored");
    a.resize();
    b.resize();
    await vi.advanceTimersByTimeAsync(175);
  });
  expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(id, 90, 24);
  expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(id, "A");
  apiMocks.resize.mockClear();
  a.resize();
  fireEvent.click(screen.getByRole("button", { name: "Take control" }));
  expect(a.term.options.disableStdin).toBe(true);
  expect(b.term.options.disableStdin).toBe(false);
  expect(a.term.wheelHandler!(wheel)).toBe(false);
  expect(b.term.wheelHandler!(wheel)).toBe(true);
  expect(b.term.focus).toHaveBeenCalledOnce();
  expect(b.term.cols).toBe(132);
  expect(a.term.cols).toBe(132);
  await act(async () => {
    a.term.emitData("stale");
    b.term.emitData("B");
    await vi.advanceTimersByTimeAsync(175);
  });
  expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(id, 132, 24);
  expect(apiMocks.write.mock.calls).toEqual([
    [id, "A"],
    [id, "B"],
  ]);
  b.unmount();
  expect(screen.queryByRole("button", { name: "Take control" })).toBeNull();
  expect(a.term.options.disableStdin).toBe(false);
  expect(a.term.cols).toBe(90);
  expect(apiMocks.detach).not.toHaveBeenCalled();
  await act(async () => a.term.emitData("C"));
  expect(apiMocks.write.mock.calls).toEqual([
    [id, "A"],
    [id, "B"],
    [id, "C"],
  ]);
  a.unmount();
  await act(async () => {});
  expect(apiMocks.detach).toHaveBeenCalledExactlyOnceWith("space", id);
  expect(apiMocks.open).toHaveBeenCalledTimes(2);
  expect(apiMocks.close).not.toHaveBeenCalled();
});

it("discards buffered input even if control returns before the in-flight write finishes", async () => {
  const a = await show(90);
  await show(132);
  let finish!: () => void;
  apiMocks.write.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
  );
  a.term.emitData("first");
  a.term.emitData("pending");
  fireEvent.click(screen.getByRole("button", { name: "Take control" }));
  fireEvent.click(screen.getByRole("button", { name: "Take control" }));
  await act(async () => finish());
  await act(async () => a.term.emitData("new"));
  expect(apiMocks.write.mock.calls).toEqual([
    [id, "first"],
    [id, "new"],
  ]);
});

it("releases a hidden Hub owner and keeps control with the visible terminal when the Hub reappears", async () => {
  const a = await show(90);
  await act(async () => {
    a.container.hidden = true;
  });
  const b = await show(132);
  expect(a.term.options.disableStdin).toBe(true);
  expect(b.term.options.disableStdin).toBe(false);
  await act(async () => {
    a.container.hidden = false;
  });
  await act(async () => {
    a.term.emitData("stale");
    b.term.emitData("ok");
  });
  expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(id, "ok");
});

async function settlePopup() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(200);
  });
}

it.each([
  {
    name: "context menu",
    popup: (
      <ContextMenu>
        <ContextMenuTrigger>Project</ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem>Rename</ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    ),
    open: () => fireEvent.contextMenu(screen.getByText("Project")),
    role: "menu",
    modal: true,
  },
  {
    name: "option select",
    popup: (
      <OptionSelect
        aria-label="Layout"
        value="grid"
        options={[{ value: "grid", label: "Grid" }]}
        onValueChange={vi.fn()}
      />
    ),
    open: () => {
      // Radix scrolls the selected option into view, which jsdom doesn't implement.
      if (!Element.prototype.scrollIntoView) {
        Element.prototype.scrollIntoView = vi.fn();
        onTestFinished(() => {
          Reflect.deleteProperty(Element.prototype, "scrollIntoView");
        });
      }
      fireEvent.keyDown(screen.getByRole("combobox"), { key: "Enter" });
    },
    role: "listbox",
    modal: true,
  },
  ...[true, false].map((modal) => ({
    name: modal ? "modal popover" : "nonmodal popover",
    popup: (
      <Popover modal={modal}>
        <PopoverTrigger>Options</PopoverTrigger>
        <PopoverContent>Settings</PopoverContent>
      </Popover>
    ),
    open: () => fireEvent.click(screen.getByRole("button", { name: "Options" })),
    role: "dialog",
    modal,
  })),
])("keeps Herdr control and size through $name", async ({ popup, open, role, modal }) => {
  const a = await show(90);
  a.resize();
  await settlePopup();
  expect(apiMocks.resize).toHaveBeenCalledWith(id, 90, 24);
  render(<TooltipProvider>{popup}</TooltipProvider>);
  apiMocks.resize.mockClear();
  open();
  await settlePopup();
  const overlay = screen.getByRole(role);
  // Modal portals hide the app from the accessibility tree, but it is still painted.
  expect(a.container.textContent).not.toContain("Take control");
  expect(a.container.textContent).not.toContain("Read only");
  if (modal) {
    expect(a.term.options.disableStdin).toBe(true);
    a.term.emitData("blocked");
  }
  fireEvent.keyDown(overlay, { key: "Escape" });
  await settlePopup();
  expect(screen.queryByRole(role)).toBeNull();
  expect(a.term.options.disableStdin).toBe(false);
  expect(apiMocks.resize).not.toHaveBeenCalled();
  await act(async () => a.term.emitData("live"));
  expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(id, "live");
});

it("keeps the chosen controller through a dialog and its nested menu", async () => {
  const a = await show(90);
  const b = await show(132);
  fireEvent.click(screen.getByRole("button", { name: "Take control" }));
  await settlePopup();
  apiMocks.resize.mockClear();
  render(
    <TooltipProvider>
      <Dialog defaultOpen>
        <DialogContent aria-describedby={undefined}>
          <DialogTitle>Preferences</DialogTitle>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button">Switch mode</button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem>Terminal</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </DialogContent>
      </Dialog>
    </TooltipProvider>,
  );
  await settlePopup();
  expect(b.term.options.disableStdin).toBe(true);
  expect(b.container.textContent).not.toContain("Take control");
  fireEvent.keyDown(screen.getByRole("button", { name: /Switch mode/ }), { key: "Enter" });
  await settlePopup();
  expect(b.term.options.disableStdin).toBe(true);
  expect(b.container.textContent).not.toContain("Take control");
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  await settlePopup();
  expect(b.term.options.disableStdin).toBe(true);
  expect(b.container.textContent).not.toContain("Take control");
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  await settlePopup();
  expect(a.term.options.disableStdin).toBe(true);
  expect(b.term.options.disableStdin).toBe(false);
  expect(a.container.textContent).toContain("Take control");
  expect(b.container.textContent).not.toContain("Take control");
  expect(apiMocks.resize).not.toHaveBeenCalled();
});

it("tracks inert panels without a resize and never writes from behind an overlay", async () => {
  const a = await show(90);
  const b = await show(132);
  await act(async () => {
    a.container.setAttribute("inert", "");
  });
  expect(a.term.options.disableStdin).toBe(true);
  expect(b.term.options.disableStdin).toBe(false);
  await act(async () => {
    b.container.setAttribute("aria-hidden", "true");
  });
  await act(async () => {
    a.term.emitData("hidden");
    b.term.emitData("hidden");
  });
  expect(apiMocks.write).not.toHaveBeenCalled();
  await act(async () => {
    a.container.removeAttribute("inert");
  });
  await act(async () => a.term.emitData("live"));
  expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(id, "live");
});

it("restores focus and input when a suspended single Herdr viewer resumes from inert", async () => {
  const a = await show(90);
  expect(a.term.focus).toHaveBeenCalledOnce();
  a.term.focus.mockClear();
  await act(async () => {
    a.container.setAttribute("inert", "");
  });
  expect(a.term.options.disableStdin).toBe(true);
  expect(a.container.textContent).not.toContain("Take control");
  expect(a.term.focus).not.toHaveBeenCalled();
  await act(async () => {
    a.container.removeAttribute("inert");
  });
  expect(a.term.options.disableStdin).toBe(false);
  expect(a.term.focus).toHaveBeenCalledOnce();
  await act(async () => a.term.emitData("live"));
  expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(id, "live");
});

it("withholds early replay from xterm until this viewer passes native attachment", async () => {
  let finish!: () => void;
  apiMocks.open.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
  );
  const a = await show(90);
  receiveTerminalOutput([
    { id, data: "unrelated output" },
    { id, data: "replay", reset: true },
    { id, data: " + live" },
  ]);
  expect(a.term.writes).toEqual([]);
  await act(async () => finish());
  expect(a.term.writes).toEqual(["replay + live"]);
  receiveTerminalOutput([{ id, data: "next" }]);
  expect(a.term.writes).toEqual(["replay + live", "next"]);
});

it("never parses another view's output when a new attachment is refused", async () => {
  const a = await show(90);
  let deny!: (error: Error) => void;
  apiMocks.open.mockImplementationOnce(
    () =>
      new Promise<void>((_, reject) => {
        deny = reject;
      }),
  );
  const b = await show(132);
  receiveTerminalOutput([{ id, data: "sensitive", reset: true }]);
  expect(a.term.writes).toEqual(["sensitive"]);
  expect(b.term.writes).toEqual([]);
  await act(async () => deny(new Error("Access changed")));
  receiveTerminalOutput([{ id, data: "after refusal" }]);
  expect(a.term.writes).toEqual(["sensitive", "after refusal"]);
  expect(b.term.writes).toEqual([]);
  expect(apiMocks.detach).not.toHaveBeenCalled();
});
