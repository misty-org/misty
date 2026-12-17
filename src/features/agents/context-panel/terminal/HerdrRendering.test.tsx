import { act, cleanup, render } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiMocks, fontMocks, resizeMocks, xtermMocks } from "./terminal_view.fixture";
import { TerminalView } from "./TerminalView";
import { clearTerminalSessionState } from "./sessions";
import {
  herdrGridOptions,
  observeTerminalSize,
  terminalResizeReporter,
} from "./terminal_rendering";
import { initialHerdrGrid } from "./herdr_launch_grid";

const id = "tui-" + crypto.randomUUID();
const root = document.documentElement;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame"] });
  vi.stubGlobal("ResizeObserver", resizeMocks.FakeResizeObserver);
  xtermMocks.instances.length = 0;
  xtermMocks.fits.length = 0;
  resizeMocks.callbacks.length = 0;
  vi.clearAllMocks();
});

afterEach(async () => {
  cleanup();
  await Promise.resolve();
  clearTerminalSessionState(id);
  root.removeAttribute("style");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function tick(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function show() {
  const view = render(
    <TerminalView id={id} cwd="" modeScope="space" attachOnly focused onCloseTab={() => {}} />,
  );
  await act(async () => {});
  const term = xtermMocks.instances[0]!;
  term.openedWith!.getClientRects = () => ({ length: 1 }) as DOMRectList;
  const fit = xtermMocks.fits[0]!;
  await tick(500);
  const resize = resizeMocks.callbacks[0]!;
  return { ...view, term, fit, refit: () => resize([], {} as ResizeObserver) };
}

it("waits for the code font and measures an inert xterm without a PTY or a leftover canvas", async () => {
  const stage = document.createElement("div");
  document.body.appendChild(stage);
  stage.getClientRects = () => [new DOMRect(0, 0, 640, 384)] as unknown as DOMRectList;
  const fonts = Object.getOwnPropertyDescriptor(document, "fonts");
  fontMocks.pending.length = 0;
  Object.defineProperty(document, "fonts", { configurable: true, value: { load: fontMocks.load } });
  try {
    const measured = initialHerdrGrid(stage);
    await tick(100);
    expect(fontMocks.load).toHaveBeenCalledWith(expect.stringContaining("Symbols Nerd Font Mono"));
    expect(xtermMocks.instances).toHaveLength(0);
    fontMocks.pending[0]!.resolve();
    await tick(40);
    expect(await measured).toEqual({ cols: 80, rows: 24 });
    const term = xtermMocks.instances[0]!;
    expect(term.options).toMatchObject({ disableStdin: true, scrollback: 0, lineHeight: 1.1 });
    expect((term.openedWith as HTMLElement).inert).toBe(true);
    expect(term.disposed).toBe(true);
    expect(stage.childElementCount).toBe(0);
    expect(apiMocks.open).not.toHaveBeenCalled();
  } finally {
    if (fonts) Object.defineProperty(document, "fonts", fonts);
    else Reflect.deleteProperty(document, "fonts");
    stage.remove();
  }
});

it("measures only a designated inert destination behind a computer picker", async () => {
  const { container } = render(
    <div aria-hidden="true" inert>
      <div data-herdr-stage="" />
    </div>,
  );
  const stage = container.querySelector<HTMLElement>("[data-herdr-stage]")!;
  stage.getClientRects = () => [new DOMRect(0, 0, 640, 384)] as unknown as DOMRectList;
  const hidden = expect(initialHerdrGrid(stage)).rejects.toThrow(/enlarge/);
  await tick(2050);
  await hidden;
  expect(xtermMocks.instances).toHaveLength(0);
  stage.setAttribute("data-herdr-measure", "");
  const grid = initialHerdrGrid(stage);
  await tick(500);
  expect(await grid).toEqual({ cols: 80, rows: 24 });
  expect(xtermMocks.instances[0]!.disposed).toBe(true);
  expect(apiMocks.open).not.toHaveBeenCalled();
  expect(stage.childElementCount).toBe(0);
});

it("waits for a visible first grid and resizes immediately after native attachment", async () => {
  let approve!: () => void;
  apiMocks.open.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        approve = resolve;
      }),
  );
  const { container } = render(
    <TerminalView id={id} cwd="" modeScope="space" attachOnly focused onCloseTab={() => {}} />,
  );
  await act(async () => {});
  const term = xtermMocks.instances[0]!;
  term.openedWith!.getClientRects = () => ({ length: 1 }) as DOMRectList;
  const fit = xtermMocks.fits[0]!;
  fit.proposeDimensions.mockReturnValue({ cols: 2, rows: 1 });
  await tick(500);
  expect(apiMocks.open).not.toHaveBeenCalled();
  await act(async () => container.setAttribute("inert", ""));
  fit.proposeDimensions.mockReturnValue({ cols: 142, rows: 45 });
  fit.fit.mockImplementation(() => term.resize(142, 45));
  resizeMocks.callbacks[0]!([], {} as ResizeObserver);
  expect(apiMocks.open).not.toHaveBeenCalled();
  await act(async () => container.removeAttribute("inert"));
  expect(apiMocks.open).toHaveBeenCalledExactlyOnceWith(id, "", 142, 45, true, true, "space");
  await tick(200);
  expect(apiMocks.resize).not.toHaveBeenCalled();
  await act(async () => approve());
  expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(id, 142, 45);
  await tick(200);
  expect(apiMocks.resize).toHaveBeenCalledOnce();
});

it("uses the full TUI surface, its own scrollback and live Misty typography and colors", async () => {
  root.style.setProperty("--spacing", "4.4px");
  root.style.setProperty("--font-mono", '"Code Mono", monospace');
  root.style.setProperty("--misty-theme-bg", "#151518");
  root.style.setProperty("--misty-theme-text", "#dedede");
  const { term } = await show();
  expect(term.openedWith!.closest('[data-terminal-renderer="herdr"]')).toBeTruthy();
  expect(term.options).toMatchObject({
    scrollback: 0,
    allowTransparency: true,
    customGlyphs: true,
    rescaleOverlappingGlyphs: true,
    drawBoldTextInBrightColors: false,
    windowOptions: { getCellSizePixels: true },
    theme: { background: "#151518", foreground: "#dedede" },
    lineHeight: 1.1,
    letterSpacing: 0,
  });
  expect(term.options.fontSize).toBeCloseTo(13.75);
  expect(term.options.fontFamily).toMatch(/^"Code Mono", "Symbols Nerd Font Mono".*monospace$/);
  await act(async () => {
    root.style.setProperty("--font-mono", "Menlo");
    root.style.setProperty("--spacing", "4px");
    root.style.setProperty("--misty-theme-bg", "#f4f4f5");
    root.style.setProperty("--misty-terminal-blue", "#1288bc");
  });
  expect(term.options.fontFamily).toMatch(/^Menlo/);
  expect(term.options.fontSize).toBeCloseTo(12.5);
  expect(term.options.theme).toMatchObject({ background: "#f4f4f5", blue: "#1288bc" });
  expect(apiMocks.open).toHaveBeenCalledOnce();
});

it("coalesces renderer size changes outside the observed screen's resize delivery", async () => {
  const host = document.createElement("div");
  const screen = document.createElement("div");
  const fit = vi.fn();
  const observer = observeTerminalSize(host, screen, fit);
  const notify = (target: Element) =>
    resizeMocks.callbacks[0]!([{ target } as ResizeObserverEntry], {} as ResizeObserver);
  notify(host);
  expect(fit).toHaveBeenCalledOnce();
  notify(screen);
  notify(screen);
  expect(fit).toHaveBeenCalledOnce();
  await tick(30);
  expect(fit).toHaveBeenCalledTimes(2);
  notify(screen);
  observer.dispose();
  await tick(30);
  expect(fit).toHaveBeenCalledTimes(2);
});

it("ignores hidden and zero-sized fits and coalesces split dragging into the latest cell grid", async () => {
  const { container, term, fit, refit } = await show();
  fit.fit.mockClear();
  apiMocks.resize.mockClear();
  fit.proposeDimensions.mockReturnValue({ cols: 2, rows: 1 });
  refit();
  await tick(130);
  expect(fit.fit).not.toHaveBeenCalled();
  expect(term.cols).toBe(80);
  expect(apiMocks.resize).not.toHaveBeenCalled();
  fit.proposeDimensions.mockReturnValue({ cols: 110, rows: 30 });
  let width = 110;
  fit.fit.mockImplementation(() => term.resize(width, 30));
  await act(async () => container.setAttribute("aria-hidden", "true"));
  await tick(130);
  expect(fit.fit).not.toHaveBeenCalled();
  expect(apiMocks.resize).not.toHaveBeenCalled();
  await act(async () => container.removeAttribute("aria-hidden"));
  for (width = 110; width <= 113; width++) {
    refit();
    await tick(30);
  }
  expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(id, 113, 30);
  width = 113;
  refit();
  await tick(150);
  expect(apiMocks.resize).toHaveBeenCalledOnce();
});

it("tracks the local xterm cell pitch even when the grid is unchanged", async () => {
  const { container, term, refit } = await show();
  apiMocks.resize.mockClear();
  term.element = document.createElement("div");
  const screen = document.createElement("div");
  screen.className = "xterm-screen";
  term.element.appendChild(screen);
  let width = 620;
  Object.defineProperties(screen, {
    clientWidth: { get: () => width },
    clientHeight: { value: 384 },
  });
  refit();
  await tick(130);
  expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(id, 80, 24, { width: 640, height: 384 });
  refit();
  await tick(130);
  expect(apiMocks.resize).toHaveBeenCalledOnce();
  await act(async () => container.setAttribute("inert", ""));
  width = 720;
  refit();
  await tick(130);
  expect(apiMocks.resize).toHaveBeenCalledOnce();
  await act(async () => container.removeAttribute("inert"));
  refit();
  await tick(130);
  expect(apiMocks.resize).toHaveBeenLastCalledWith(id, 80, 24, { width: 720, height: 384 });
  width = 0;
  refit();
  await tick(130);
  expect(apiMocks.resize).toHaveBeenLastCalledWith(id, 80, 24);
});

it("passes modified Enter through the TUI protocol, excluding IME, plain and hidden input", async () => {
  const { term, container } = await show();
  const press = (options: KeyboardEventInit) =>
    new KeyboardEvent("keydown", { key: "Enter", cancelable: true, ...options });
  for (const init of [{ shiftKey: true }, { ctrlKey: true }, { shiftKey: true, ctrlKey: true }]) {
    const event = press(init);
    expect(term.keyHandler!(event)).toBe(false);
    expect(event.defaultPrevented).toBe(true);
  }
  expect(term.keyHandler!(press({}))).toBe(true);
  expect(term.keyHandler!(press({ shiftKey: true, isComposing: true }))).toBe(true);
  expect(term.keyHandler!(press({ ctrlKey: true, altKey: true }))).toBe(true);
  expect(term.keyHandler!(press({ shiftKey: true, metaKey: true }))).toBe(true);
  await tick(25);
  container.setAttribute("inert", "");
  term.keyHandler!(press({ shiftKey: true }));
  await tick(25);
  expect(apiMocks.write.mock.calls.map(([, data]) => data).join("")).toBe(
    "\x1b[13;2u\x1b[13;5u\x1b[13;6u",
  );
});

it.each([
  ["Tab", 9],
  ["Backspace", 127],
] as const)(
  "passes Ctrl+%s to Herdr without collapsing it into a different key",
  async (key, code) => {
    const { term, container } = await show();
    const press = (init: KeyboardEventInit) =>
      new KeyboardEvent("keydown", { key, cancelable: true, ...init });
    for (const init of [
      {},
      { shiftKey: true },
      { ctrlKey: true, isComposing: true },
      { ctrlKey: true, altKey: true },
      { ctrlKey: true, metaKey: true },
      { key: "b", ctrlKey: true },
    ]) {
      expect(term.keyHandler!(press(init))).toBe(true);
    }
    const handled = press({ ctrlKey: true });
    handled.preventDefault();
    expect(term.keyHandler!(handled)).toBe(true);
    for (const shiftKey of [false, true]) {
      const event = press({ ctrlKey: true, shiftKey });
      expect(term.keyHandler!(event)).toBe(false);
      expect(event.defaultPrevented).toBe(true);
    }
    await tick(25);
    container.setAttribute("inert", "");
    expect(term.keyHandler!(press({ ctrlKey: true }))).toBe(false);
    await tick(25);
    expect(apiMocks.write.mock.calls.map(([, data]) => data).join("")).toBe(
      "\x1b[" + code + ";5u\x1b[" + code + ";6u",
    );
  },
);

it("lets Herdr resolve physical Ctrl chords and keeps layout text and browser controls distinct", async () => {
  const { term, container } = await show();
  const press = (init: KeyboardEventInit = {}) =>
    new KeyboardEvent("keydown", {
      key: "A",
      code: "KeyA",
      ctrlKey: true,
      shiftKey: true,
      cancelable: true,
      ...init,
    });
  for (const init of [
    { ctrlKey: false },
    { shiftKey: false },
    { isComposing: true },
    { altKey: true },
    { metaKey: true },
    { key: "C", code: "KeyC" },
    { key: "V", code: "KeyV" },
    { key: "Dead" },
    { key: "Process" },
    { key: "и", code: "", shiftKey: false },
  ])
    expect(term.keyHandler!(press(init))).toBe(true);
  const altGr = press();
  vi.spyOn(altGr, "getModifierState").mockImplementation((key) => key === "AltGraph");
  expect(term.keyHandler!(altGr)).toBe(true);
  for (const event of [
    press(),
    press({ key: "и", code: "KeyB", shiftKey: false }),
    press({ key: "И", code: "KeyB" }),
    press({ key: "ö", code: "KeyP", shiftKey: false }),
  ]) {
    expect(term.keyHandler!(event)).toBe(false);
    expect(event.defaultPrevented).toBe(true);
  }
  await tick(25);
  container.setAttribute("inert", "");
  expect(term.keyHandler!(press())).toBe(false);
  await tick(25);
  expect(apiMocks.write.mock.calls.map(([, data]) => data).join("")).toBe(
    "\x1b[97;6u\x1b[1080::98;5u\x1b[1080;6u\x1b[246::112;5u",
  );
});

it("follows Herdr capture changes and blocks scroll or page input from an inactive viewer", async () => {
  const { container, term } = await show();
  const wheel = new WheelEvent("wheel", { deltaY: -1 });
  for (const mode of ["none", "x10", "vt200", "drag", "any"]) {
    term.modes.mouseTrackingMode = mode;
    expect(term.wheelHandler!(wheel)).toBe(mode !== "none" && mode !== "x10");
  }
  const page = (init: KeyboardEventInit) =>
    new KeyboardEvent("keydown", { key: "PageDown", shiftKey: true, ...init });
  for (const init of [{ metaKey: true }, { isComposing: true }, { keyCode: 229 }])
    expect(term.keyHandler!(page(init))).toBe(true);
  container.setAttribute("inert", "");
  expect(term.wheelHandler!(wheel)).toBe(false);
  expect(term.keyHandler!(page({}))).toBe(false);
  await tick(25);
  expect(apiMocks.write).not.toHaveBeenCalled();
});

it("serializes paired resizes and ignores stale errors after a control transfer", async () => {
  let width = 80;
  let reject!: (error: Error) => void;
  const first = new Promise<void>((_, failed) => {
    reject = failed;
  });
  const send = vi.fn().mockReturnValueOnce(first).mockResolvedValue(undefined);
  const failed = vi.fn();
  const resize = terminalResizeReporter(
    true,
    true,
    () => ({ cols: width, rows: 24 }),
    send,
    failed,
  );
  resize.schedule();
  await tick(149);
  expect(send).not.toHaveBeenCalled();
  await tick(1);
  width = 92;
  resize.schedule();
  await tick(300);
  expect(send).toHaveBeenCalledExactlyOnceWith({ cols: 80, rows: 24 });
  resize.cancel();
  width = 100;
  resize.schedule();
  reject(new Error("former owner"));
  await tick(160);
  expect(failed).not.toHaveBeenCalled();
  expect(send).toHaveBeenCalledTimes(2);
  expect(send).toHaveBeenLastCalledWith({ cols: 100, rows: 24 });
  resize.cancel();
});

it("keeps borders aligned around wide glyphs in the actual xterm alternate screen", async () => {
  vi.useRealTimers();
  const term = new Terminal({ ...herdrGridOptions(), cols: 24, rows: 4 });
  try {
    await new Promise<void>((done) =>
      term.write("\x1b[?1049h\x1b[1;1H┌──┬──┐\x1b[2;1H│● │中│\x1b[3;1H└──┴──┘", done),
    );
    expect(term.buffer.active.type).toBe("alternate");
    expect(term.buffer.active.getLine(1)?.getCell(4)?.getWidth()).toBe(2);
    expect([0, 1, 2].map((y) => term.buffer.active.getLine(y)?.getCell(6)?.getChars())).toEqual([
      "┐",
      "│",
      "┘",
    ]);
  } finally {
    term.dispose();
  }
});

it("fits a paired snapshot before the first write without granting early input or resizing its host", async () => {
  let finish!: () => void;
  const peer = {
    ready: new Promise<void>((resolve) => {
      finish = resolve;
    }),
    release: vi.fn(),
    input: vi.fn(async () => {}),
    resize: vi.fn(async () => {}),
  };
  const firstWrite = vi.fn();
  const connect = vi.fn((write: (bytes: Uint8Array, reset: boolean) => void) => {
    const term = xtermMocks.instances[0]!;
    firstWrite(term.cols, term.rows);
    write(new Uint8Array([65]), true);
    return peer;
  });
  const { container } = render(
    <TerminalView
      id={"tui-paired-" + "a".repeat(32) + "-herdr-" + "b".repeat(32)}
      cwd="/fixture"
      pairedHerdr
      attachOnly
      focused
      connectPeer={connect}
      onCloseTab={() => {}}
    />,
  );
  await act(async () => {});
  const term = xtermMocks.instances[0]!;
  const host = term.openedWith!;
  host.getClientRects = () => ({ length: 1 }) as DOMRectList;
  const fit = xtermMocks.fits[0]!;
  fit.proposeDimensions.mockReturnValue({ cols: 2, rows: 1 });
  await tick(500);
  expect(connect).not.toHaveBeenCalled();
  await act(async () => container.setAttribute("inert", ""));
  fit.proposeDimensions.mockReturnValue({ cols: 152, rows: 44 });
  fit.fit.mockImplementation(() => term.resize(152, 44));
  resizeMocks.callbacks[0]!([], {} as ResizeObserver);
  expect(connect).not.toHaveBeenCalled();
  await act(async () => container.removeAttribute("inert"));
  expect(firstWrite).toHaveBeenCalledExactlyOnceWith(152, 44);
  expect(term.writes).toHaveLength(1);
  expect(host.hasAttribute("inert")).toBe(true);
  term.emitData("before");
  await tick(300);
  expect(peer.resize).not.toHaveBeenCalled();
  expect(peer.input).not.toHaveBeenCalled();
  await act(async () => finish());
  expect(host.hasAttribute("inert")).toBe(false);
  expect(peer.resize).toHaveBeenCalledExactlyOnceWith(152, 44);
  await tick(300);
  expect(peer.resize).toHaveBeenCalledTimes(1);
  await act(async () => term.emitData("after"));
  expect(peer.input).toHaveBeenCalledExactlyOnceWith("after");
  expect(apiMocks.open).not.toHaveBeenCalled();
});
