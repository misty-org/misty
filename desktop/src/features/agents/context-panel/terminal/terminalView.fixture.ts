import { vi } from "vitest";

const apiMocks = vi.hoisted(() => ({
  claim: vi.fn<(_host: HTMLElement, _claim: (event: KeyboardEvent) => boolean) => () => void>(() =>
    vi.fn(),
  ),
  open: vi.fn(async () => {}),
  scrollback: vi.fn(async () => "alpha\nbeta\n"),
  write: vi.fn<(id: string, data: string) => Promise<void>>(async () => {}),
  resize: vi.fn(async () => {}),
  close: vi.fn(async () => {}),
}));
vi.mock("@features/settings/shortcuts", async () => {
  const { terminalCommands } = await import("@shared/shortcuts/terminalCommands");
  const { shortcutMatchesEvent } = await import("@misty-ui/desktop");
  return {
    claimShortcuts: apiMocks.claim,
    useShortcutLabel: () => "",
    shortcutBindingMatches: (id: string, event: KeyboardEvent) => {
      const platform = navigator.platform.includes("Mac") ? "macos" : "windows";
      const pair = terminalCommands.find((entry) => entry.id === id)?.defaults[platform];
      return (
        shortcutMatchesEvent(pair?.primary, event) || shortcutMatchesEvent(pair?.alternate, event)
      );
    },
  };
});
vi.mock("./terminalApi", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  terminalAPI: apiMocks,
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ listen: vi.fn(async () => () => {}) }),
}));

vi.mock("./openTarget", () => ({
  openTerminalPath: vi.fn(),
  openTerminalUrl: vi.fn(),
  resolveTerminalPath: () => null,
}));

const xtermMocks = vi.hoisted(() => {
  const instances: FakeTerminal[] = [];
  const fits: FakeFitAddon[] = [];

  class FakeTerminal {
    focus = vi.fn();
    keyHandler?: (event: KeyboardEvent) => boolean;
    modes = { mouseTrackingMode: "none", bracketedPasteMode: true };
    parsed = new Set<() => void>();
    onWriteParsed(handler: () => void) {
      this.parsed.add(handler);
      return { dispose: () => this.parsed.delete(handler) };
    }
    wheelHandler?: (event: WheelEvent) => boolean;
    attachCustomWheelEventHandler(callback: (event: WheelEvent) => boolean) {
      this.wheelHandler = callback;
    }
    attachCustomKeyEventHandler(callback: (event: KeyboardEvent) => boolean) {
      this.keyHandler = callback;
    }
    input(data: string) {
      this.emitData(data);
    }
    scrollToTop = vi.fn();
    scrollToBottom = vi.fn();
    resize(cols: number, rows: number) {
      this.cols = cols;
      this.rows = rows;
    }
    cols = 80;
    rows = 24;
    writes: string[] = [];
    openedWith: Element | null = null;
    disposed = false;
    element: HTMLElement | undefined = undefined;
    fontFamilySets: string[] = [];
    options: Record<string, unknown>;
    private family: string;

    constructor(options: { fontFamily: string; fontSize: number; theme: unknown }) {
      this.family = options.fontFamily;
      // The getter below needs this instance, not the options object it sits on.
      // eslint-disable-next-line @typescript-eslint/no-this-alias
      const self = this;
      this.options = {
        ...options,
        theme: options.theme,
        fontSize: options.fontSize,
        get fontFamily() {
          return self.family;
        },
        set fontFamily(value: string) {
          if (self.family === value) return;
          self.family = value;
          self.fontFamilySets.push(value);
        },
      };
      instances.push(this);
    }

    loadAddon() {}
    open(el: Element) {
      this.openedWith = el;
    }
    reset() {
      this.writes = [];
    }
    write(data: string) {
      this.writes.push(data);
    }
    registerLinkProvider = vi.fn(() => ({ dispose() {} }));
    onData(handler: (data: string) => void) {
      this.dataHandler = handler;
      return {
        dispose: () => {
          this.dataHandler = null;
        },
      };
    }
    dataHandler: ((data: string) => void) | null = null;
    emitData(data: string) {
      this.dataHandler?.(data);
    }
    clear = vi.fn();
    selectAll = vi.fn();
    paste = vi.fn();
    getSelection() {
      return "";
    }
    dispose() {
      this.disposed = true;
    }
  }

  class FakeFitAddon {
    proposeDimensions = vi.fn(() => ({ cols: 80, rows: 24 }));
    fit = vi.fn();
    dispose() {}
    constructor() {
      fits.push(this);
    }
  }

  class FakeWebglAddon {
    onContextLoss() {}
    dispose() {}
  }

  class FakeImageAddon {
    dispose() {}
  }

  return { instances, fits, FakeTerminal, FakeFitAddon, FakeWebglAddon, FakeImageAddon };
});

vi.mock("@shared/lib/terminal/xtermLoader", () => ({
  loadXterm: async () => ({
    Terminal: xtermMocks.FakeTerminal,
    FitAddon: xtermMocks.FakeFitAddon,
    WebglAddon: xtermMocks.FakeWebglAddon,
    ImageAddon: xtermMocks.FakeImageAddon,
  }),
}));

const resizeMocks = vi.hoisted(() => {
  const callbacks: ResizeObserverCallback[] = [];
  class FakeResizeObserver {
    constructor(cb: ResizeObserverCallback) {
      callbacks.push(cb);
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  return { callbacks, FakeResizeObserver };
});

const fontMocks = vi.hoisted(() => {
  const pending: Array<{ font: string; resolve: () => void }> = [];
  const load = vi.fn(
    (font: string) =>
      new Promise<void>((resolve) => {
        pending.push({ font, resolve });
      }),
  );
  return { pending, load };
});

export { apiMocks, xtermMocks, resizeMocks, fontMocks };
