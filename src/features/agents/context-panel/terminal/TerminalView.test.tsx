// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { apiMocks, xtermMocks, resizeMocks, fontMocks } from "./terminal_view.fixture";
import { TerminalView } from "./TerminalView";
import {
  DEFAULT_MONO_STACK,
  TERMINAL_FONT_SIZE,
  computedMonoFontStack,
} from "@/shared/lib/terminal/appearance";
import {
  clearTerminalSessionState,
  receiveTerminalClosed,
  receiveTerminalOutput,
} from "./sessions";
import { TERMINAL_GONE } from "./terminal_api";

const ID = "tab-1";
const CWD = "/tmp/project";

describe("terminal font", () => {
  afterEach(() => vi.restoreAllMocks());

  it("prefers the computed --font-mono stack, trimmed", () => {
    vi.spyOn(window, "getComputedStyle").mockReturnValue({
      getPropertyValue: (name: string) =>
        name === "--font-mono" ? '  "Foo Bar", monospace  ' : "",
    } as unknown as CSSStyleDeclaration);
    expect(computedMonoFontStack()).toBe('"Foo Bar", monospace');
  });
});

describe("TerminalView wiring", () => {
  let container: HTMLDivElement | null = null;
  let root: Root | null = null;

  async function flush() {
    await act(async () => {
      await Promise.resolve();
    });
  }

  async function mount(attachOnly = false, focused = false, cwd = CWD) {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(
        <TerminalView
          id={ID}
          cwd={cwd}
          focused={focused}
          attachOnly={attachOnly}
          modeScope={attachOnly ? "scope" : undefined}
          onCloseTab={() => {}}
        />,
      );
    });
    await flush();
    await flush();
  }

  async function started() {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(350);
    });
    expect(apiMocks.open).toHaveBeenCalled();
  }

  async function unmount() {
    await act(async () => {
      root?.unmount();
    });
    container?.remove();
    root = null;
    container = null;
  }

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame"] });
    xtermMocks.instances.length = 0;
    xtermMocks.fits.length = 0;
    resizeMocks.callbacks.length = 0;
    fontMocks.pending.length = 0;
    fontMocks.load.mockClear();
    apiMocks.open.mockClear();
    apiMocks.claim.mockClear();
    apiMocks.scrollback.mockClear();
    apiMocks.write.mockClear();
    apiMocks.resize.mockClear();
    apiMocks.detach.mockClear();
    clearTerminalSessionState(ID);
    vi.stubGlobal("ResizeObserver", resizeMocks.FakeResizeObserver);
    Object.defineProperty(document, "fonts", {
      configurable: true,
      value: { load: fontMocks.load, add: () => {}, delete: () => {}, has: () => false },
    });
  });

  afterEach(async () => {
    if (root) await unmount();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("opens with the code font and waits for it with a legal font shorthand", async () => {
    await mount();
    await started();
    const term = xtermMocks.instances[0];
    expect(term.options.fontFamily).toBe(DEFAULT_MONO_STACK);
    expect(term.options.fontSize).toBe(TERMINAL_FONT_SIZE);
    expect(term.wheelHandler).toBeUndefined();
    expect(term.keyHandler).toBeUndefined();
    expect(term.openedWith).not.toBeNull();
    expect(xtermMocks.fits[0].fit).toHaveBeenCalled();
    expect(apiMocks.open).toHaveBeenCalledWith(ID, CWD, 80, 24, true, false, undefined);
    expect(fontMocks.load).toHaveBeenCalledWith(expect.stringMatching(/^12.5px .*monospace$/));
  });

  it("replays output the shell printed while no view was mounted", async () => {
    receiveTerminalOutput([{ id: ID, data: "hello\r\n" }]);
    await mount();
    expect(xtermMocks.instances[0].writes).toEqual(["hello\r\n"]);
    receiveTerminalOutput([{ id: ID, data: "more" }]);
    expect(xtermMocks.instances[0].writes).toEqual(["hello\r\n", "more"]);
  });

  it("draws the host's screen afresh when it sends one to replace what was there", async () => {
    receiveTerminalOutput([{ id: ID, data: "old" }]);
    await mount();
    receiveTerminalOutput([{ id: ID, data: "screen from the host", reset: true }]);
    expect(xtermMocks.instances[0].writes).toEqual(["screen from the host"]);
    receiveTerminalOutput([{ id: ID, data: "!" }]);
    expect(xtermMocks.instances[0].writes).toEqual(["screen from the host", "!"]);
  });

  it("measures the same family again once its webfont finishes loading", async () => {
    await mount();
    const term = xtermMocks.instances[0];
    const family = term.options.fontFamily as string;
    expect(term.fontFamilySets).toEqual([]);

    await act(async () => {
      fontMocks.pending.splice(0).forEach((entry) => entry.resolve());
      await Promise.resolve();
    });
    await flush();

    expect(term.fontFamilySets).toEqual([`${family}, monospace`, family]);
  });

  it("debounces resize churn into one shell resize", async () => {
    await mount();
    await started();
    const term = xtermMocks.instances[0];
    const onChange = resizeMocks.callbacks[0];
    expect(onChange).toBeTypeOf("function");

    act(() => {
      onChange([], {} as ResizeObserver);
      onChange([], {} as ResizeObserver);
    });
    expect(xtermMocks.fits[0].fit).toHaveBeenCalled();
    expect(apiMocks.resize).not.toHaveBeenCalled();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(170);
    });
    expect(apiMocks.resize).toHaveBeenCalledExactlyOnceWith(ID, term.cols, term.rows);
  });

  it("drops a late font load after unmount", async () => {
    await mount();
    const term = xtermMocks.instances[0];
    const fit = xtermMocks.fits[0];
    const setsBefore = [...term.fontFamilySets];
    const fitCalls = fit.fit.mock.calls.length;

    await unmount();
    await act(async () => {
      fontMocks.pending.splice(0).forEach((entry) => entry.resolve());
      await Promise.resolve();
    });
    await flush();

    expect(term.disposed).toBe(true);
    expect(term.fontFamilySets).toEqual(setsBefore);
    expect(fit.fit.mock.calls.length).toBe(fitCalls);
  });

  it("sends the refitted size once a slow shell start completes", async () => {
    let resolveOpen!: () => void;
    apiMocks.open.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          resolveOpen = resolve;
        }),
    );
    await mount();
    const term = xtermMocks.instances[0];
    term.cols = 96;
    term.rows = 18;
    await act(async () => {
      fontMocks.pending.splice(0).forEach((entry) => entry.resolve());
      await Promise.resolve();
      await vi.advanceTimersByTimeAsync(170);
    });
    expect(apiMocks.resize).not.toHaveBeenCalled();
    await act(async () => {
      resolveOpen();
      await Promise.resolve();
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(170);
    });
    expect(apiMocks.resize).toHaveBeenLastCalledWith(ID, 96, 18);
  });

  it("drops a pending resize when the view unmounts first", async () => {
    await mount();
    act(() => {
      resizeMocks.callbacks[0]([], {} as ResizeObserver);
    });
    await unmount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(170);
    });
    expect(apiMocks.resize).not.toHaveBeenCalled();
  });

  it("leaves the shell running when the view unmounts", async () => {
    await mount();
    await unmount();
    expect(apiMocks.close).not.toHaveBeenCalled();
  });

  it("writes typed input through the ordered queue", async () => {
    await mount();
    const term = xtermMocks.instances[0];
    await act(async () => {
      term.emitData("ab");
      term.emitData("c");
    });
    await flush();
    expect(apiMocks.write.mock.calls).toEqual([
      [ID, "ab"],
      [ID, "c"],
    ]);
  });

  it("keeps plain Ctrl letters in Shells and leaves unassigned desktop combinations available", async () => {
    await mount(true, true, "");
    await started();
    const [host, claim] = apiMocks.claim.mock.calls[0]!;
    expect(host).toBe(xtermMocks.instances[0]!.openedWith);
    for (const key of ["b", "j", "w", "c"]) {
      expect(claim(new KeyboardEvent("keydown", { key, ctrlKey: true }))).toBe(true);
    }
    for (const extra of [{ metaKey: true }, { altKey: true }, { shiftKey: true }]) {
      expect(claim(new KeyboardEvent("keydown", { key: "u", ctrlKey: true, ...extra }))).toBe(
        false,
      );
    }
    expect(xtermMocks.instances[0]!.registerLinkProvider).toHaveBeenCalledOnce();
    const release = apiMocks.claim.mock.results[0]!.value;
    await unmount();
    expect(release).toHaveBeenCalledOnce();
  });

  it("preserves legacy project links, URL links and keyboard routing in T3 shells", async () => {
    await mount();
    await started();
    expect(xtermMocks.instances[0]!.registerLinkProvider).toHaveBeenCalledTimes(2);
    expect(apiMocks.claim).not.toHaveBeenCalled();
  });

  it("does not steal focus after a delayed attach or send input from a hidden mode", async () => {
    await mount(true, true);
    const composer = document.createElement("textarea");
    document.body.appendChild(composer);
    try {
      composer.focus();
      await started();
      const term = xtermMocks.instances[0]!;
      expect(term.focus).not.toHaveBeenCalled();
      expect(document.activeElement).toBe(composer);
      container!.setAttribute("inert", "");
      await act(async () => term.emitData("ignore me"));
      expect(apiMocks.write).not.toHaveBeenCalled();
      container!.removeAttribute("inert");
      await act(async () => term.emitData("visible"));
      expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(ID, "visible");
    } finally {
      composer.remove();
    }
  });

  it("keeps paired Herdr input, mouse and resize on the chosen host without local fallback", async () => {
    const peer = {
      ready: Promise.resolve(),
      release: vi.fn(),
      resize: vi.fn(async () => {}),
      input: vi.fn(async () => {}),
    };
    const id = "tui-paired-" + "a".repeat(32) + "-herdr-" + "b".repeat(32);
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(
        <TerminalView
          id={id}
          cwd={CWD}
          connectPeer={() => peer}
          pairedHerdr
          focused
          attachOnly
          onCloseTab={() => {}}
        />,
      );
    });
    await flush();
    await act(async () => vi.advanceTimersByTimeAsync(350).then(() => undefined));
    const term = xtermMocks.instances[0]!;
    expect(term.focus).toHaveBeenCalledOnce();
    vi.spyOn(term.openedWith!, "getClientRects").mockReturnValue({ length: 1 } as DOMRectList);
    const input = "\x02v\x1b[<0;3;2M";
    await act(async () => {
      term.emitData(input);
      term.cols = 103;
      term.rows = 35;
      resizeMocks.callbacks[0]!([], {} as ResizeObserver);
      await vi.advanceTimersByTimeAsync(175);
    });
    expect(peer.input).toHaveBeenCalledExactlyOnceWith(input);
    expect(peer.resize).toHaveBeenLastCalledWith(103, 35);
    await unmount();
    expect(peer.release).toHaveBeenCalledOnce();
    expect(apiMocks.open).not.toHaveBeenCalled();
    expect(apiMocks.write).not.toHaveBeenCalled();
    expect(apiMocks.resize).not.toHaveBeenCalled();
    expect(apiMocks.detach).not.toHaveBeenCalled();
  });

  it("passes Herdr's prefix, SGR mouse, bracketed paste and live sizes to the attached PTY", async () => {
    const id = "tui-" + crypto.randomUUID();
    const onGone = vi.fn();
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(
        <TerminalView
          id={id}
          cwd={CWD}
          modeScope="one"
          focused
          attachOnly
          onGone={onGone}
          onCloseTab={() => {}}
        />,
      );
    });
    await flush();
    await started();
    expect(apiMocks.open).toHaveBeenCalledExactlyOnceWith(id, CWD, 80, 24, true, true, "one");
    const term = xtermMocks.instances[0]!;
    const surface = term.openedWith!;
    expect(term.focus).toHaveBeenCalledOnce();
    vi.spyOn(surface, "getClientRects").mockReturnValue({ length: 1 } as DOMRectList);
    const incoming = "\x1b[?1049h\x1b[?1006h\x1b[?2004h";
    receiveTerminalOutput([{ id, data: incoming, reset: true }]);
    expect(term.writes).toEqual([incoming]);
    const input = ["\x02", "v", "\x1b[<0;3;2M", "\x1b[200~foo\nbar\x1b[201~"];
    await act(async () => {
      input.forEach((data) => term.emitData(data));
      term.cols = 125;
      term.rows = 40;
      resizeMocks.callbacks[0]!([], {} as ResizeObserver);
      await vi.advanceTimersByTimeAsync(170);
    });
    expect(apiMocks.write.mock.calls.every(([target]) => target === id)).toBe(true);
    expect(apiMocks.write.mock.calls.map(([, bytes]) => bytes).join("")).toBe(input.join(""));
    expect(apiMocks.resize).toHaveBeenLastCalledWith(id, 125, 40);
    apiMocks.write.mockRejectedValueOnce(new Error(TERMINAL_GONE));
    await act(async () => term.emitData("q"));
    await flush();
    expect(onGone).toHaveBeenCalledOnce();
    expect(apiMocks.open).toHaveBeenCalledTimes(1);
    expect(apiMocks.detach).toHaveBeenCalledExactlyOnceWith("one", id);
    receiveTerminalOutput([{ id, data: "late output" }]);
    expect(term.writes).toEqual([incoming]);
    await unmount();
    expect(apiMocks.detach).toHaveBeenCalledExactlyOnceWith("one", id);
    clearTerminalSessionState(id);
  });

  it("reads the scoped PTY without sending copy commands, reopening it or losing live output", async () => {
    await mount(true);
    await started();
    const term = xtermMocks.instances[0];
    const toggle = async (copyMode: boolean) => {
      await act(async () => {
        root!.render(
          <TerminalView
            id={ID}
            cwd={CWD}
            attachOnly
            focused
            modeScope="scope"
            copyMode={copyMode}
            onExitCopyMode={() => {}}
            onCloseTab={() => {}}
          />,
        );
      });
    };
    await toggle(true);
    expect(apiMocks.scrollback).toHaveBeenCalledExactlyOnceWith("scope", ID);
    expect(container!.querySelector("textarea")?.value).toBe("alpha\nbeta");
    await act(async () => {
      term.emitData("y");
      receiveTerminalOutput([{ id: ID, data: "streaming" }]);
    });
    expect(apiMocks.write).not.toHaveBeenCalled();
    expect(term.writes).toEqual(["streaming"]);
    await toggle(false);
    expect(term.focus).toHaveBeenCalledOnce();
    await act(async () => term.emitData("z"));
    expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(ID, "z");
    expect(xtermMocks.instances).toHaveLength(1);
    expect(apiMocks.open).toHaveBeenCalledTimes(1);
  });

  it("does not restart an attached terminal or resend input after it ended", async () => {
    await mount(true);
    await started();
    apiMocks.write.mockRejectedValueOnce(new Error(TERMINAL_GONE));
    await act(async () => {
      xtermMocks.instances[0].emitData("x");
    });
    await flush();
    expect(xtermMocks.instances[0].writes.join("")).toContain("[The shell ended]");
    expect(container!.querySelector(".terminal-host")?.hasAttribute("hidden")).toBe(false);
    expect(apiMocks.open).toHaveBeenCalledExactlyOnceWith(ID, CWD, 80, 24, true, true, "scope");
    expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(ID, "x");
  });

  it("preserves final output and stops forwarding keys after the host closes a mode shell", async () => {
    await mount(true);
    await started();
    const term = xtermMocks.instances[0];
    receiveTerminalOutput([{ id: ID, data: "result" }]);
    act(() => receiveTerminalClosed(ID));
    act(() => receiveTerminalClosed(ID));
    await act(async () => term.emitData("x"));
    expect(apiMocks.write).not.toHaveBeenCalled();
    expect(term.writes).toEqual(["result", "\r\n[The shell ended]\r\n"]);
    expect(container!.querySelector(".terminal-host")?.hasAttribute("hidden")).toBe(false);
  });

  it("offers to close the stale pane if a shell ended in another view", async () => {
    apiMocks.open.mockRejectedValueOnce(new Error(TERMINAL_GONE));
    await mount(true);
    await started();
    expect(container!.textContent).toContain("Close pane");
    expect(container!.textContent).not.toContain("Retry");
    expect(apiMocks.open).toHaveBeenCalledOnce();
  });

  it("shows a denied write and blocks subsequent input until the user reconnects", async () => {
    await mount(true);
    await started();
    apiMocks.write.mockRejectedValueOnce(new Error("Access has changed"));
    await act(async () => xtermMocks.instances[0].emitData("a"));
    await act(async () => xtermMocks.instances[0].emitData("b"));
    expect(apiMocks.write).toHaveBeenCalledExactlyOnceWith(ID, "a");
    expect(container!.textContent).toContain("Access has changed");
    expect(apiMocks.open).toHaveBeenCalledOnce();
  });

  it("starts the shell again and resends input after it ended", async () => {
    await mount();
    await started();
    apiMocks.write.mockRejectedValueOnce(new Error(TERMINAL_GONE));
    const term = xtermMocks.instances[0];
    await act(async () => {
      term.emitData("x");
    });
    await flush();
    await flush();
    expect(apiMocks.open).toHaveBeenCalledTimes(2);
    expect(apiMocks.write.mock.calls).toEqual([
      [ID, "x"],
      [ID, "x"],
    ]);
  });
});
