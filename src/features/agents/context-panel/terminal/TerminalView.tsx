// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import type { IDisposable, Terminal } from "@xterm/xterm";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { cn, EmptyState, PaneLoading, notify } from "@misty/ui";
import { SquareTerminal } from "lucide-react";
import { errorText } from "@/features/agents/context-panel/project_api";
import { useTerminalFind } from "./TerminalFind";
import {
  fitTerminalGrid,
  herdrInput,
  tuiGridOptions,
  shellWindowOptions,
  inlineImageOptions,
  loadTerminalRenderer,
  observeTerminalSize,
  terminalFontMetrics,
  terminalGrid,
  pixelArgs,
  terminalResizeReporter,
  terminalTypography,
} from "./terminal_rendering";
import { terminalTheme } from "@/shared/lib/terminal/appearance";
import { terminalAppearance } from "./terminal_appearance";
import { terminalFeedback } from "./terminal_feedback";
import { attachTerminalViewer } from "./terminal_viewer";
import {
  canFocusPane,
  hiddenPanel,
  observeTerminalVisibility,
  waitForLayout,
} from "./terminal_dom";
import { TerminalMirrorBar } from "./TerminalMirrorBar";
import type { connectPairedShell } from "./paired_terminal";
import { attachInputBridge } from "./input_bridge";
import { createInputQueue } from "./input_queue";
import { isMacPlatform } from "./links";
import { localTerminalLinks } from "./local_links";
import {
  ensureTerminalOutputListener,
  hasTerminalSession,
  markTerminalClosed,
  markTerminalOpened,
  onTerminalClosed,
  receiveTerminalClosed,
  subscribeTerminalOutput,
  terminalBacklog,
} from "./sessions";
import { TerminalContextMenu, type TerminalPaneActions } from "./TerminalContextMenu";
import { visibleScrollback } from "./copy_mode";
import { TerminalCopyMode } from "./TerminalCopyMode";
import { useQuickPrompt } from "./QuickPrompt";
import { useShellShortcuts } from "./shell_shortcuts";
import { TERMINAL_GONE, terminalAPI } from "./terminal_api";
import "./terminal.css";
import { loadXterm, type XtermModules } from "@/shared/lib/terminal/xterm_loader";

export const TerminalView = memo(function TerminalView({
  id,
  cwd,
  onCloseTab,
  paneActions,
  onGone,
  attachOnly = false,
  modeScope,
  connectPeer,
  pairedTui = false,
  focused,
  copyMode = false,
  projection,
  onExitCopyMode,
  onActivate,
}: {
  id: string;
  cwd: string;
  onCloseTab: () => void;
  paneActions?: TerminalPaneActions;
  /** A client or its host exited. A new launch requires a separate user gesture. */
  onGone?: () => void;
  /** Mode changes may reconnect to a running shell, never start one. */
  attachOnly?: boolean;
  modeScope?: string;
  connectPeer?: (
    write: (bytes: Uint8Array, reset: boolean) => void,
    interrupt: (error: unknown) => void,
  ) => ReturnType<typeof connectPairedShell>;
  pairedTui?: boolean;
  focused?: boolean;
  copyMode?: boolean;
  projection?: ReactNode;
  onExitCopyMode?: () => void;
  onActivate?: () => void;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const gone = useRef(onGone);
  useLayoutEffect(() => {
    gone.current = onGone;
  }, [onGone]);
  const herdr = Boolean(
    attachOnly && (connectPeer ? pairedTui : modeScope && id.startsWith("tui-")),
  );
  const shell = attachOnly && !!modeScope && !connectPeer && !herdr;
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(() => !attachOnly && Boolean(terminalBacklog(id)));
  const [attempt, setAttempt] = useState(0);
  const [xterm, setXterm] = useState<XtermModules | null>(null);
  const [controlState, setControlState] = useState<(() => void) | "suspended" | null>(null);
  const takeControl = typeof controlState === "function" ? controlState : null;
  const liveTermRef = useRef<Terminal | null>(null);
  const readOnly = copyMode || Boolean(projection);
  const inputSuspended = useRef(false);
  const find = useTerminalFind(
    hostRef,
    liveTermRef,
    shell && !readOnly,
    ready && !readOnly && !herdr && !connectPeer && !error,
    id,
  );
  useShellShortcuts(hostRef, liveTermRef, shell && ready && !error && !copyMode, {
    projected: Boolean(projection),
    paneActions,
    close: onCloseTab,
    find: find.open,
  });
  const getTerminal = useCallback(() => (inputSuspended.current ? null : liveTermRef.current), []);
  const readScrollback = useCallback(async () => {
    if (modeScope) return terminalAPI.scrollback(modeScope, id);
    // Legacy chat PTYs can only read the transcript already displayed in this view.
    const buffer = liveTermRef.current?.buffer.active;
    if (!buffer) throw new Error(TERMINAL_GONE);
    return visibleScrollback(buffer);
  }, [modeScope, id]);

  useLayoutEffect(() => {
    const returning = inputSuspended.current && focused !== false;
    inputSuspended.current = readOnly;
    if (!(focused || returning) || !ready || error || readOnly || controlState) return;
    if (!hostRef.current || !canFocusPane(hostRef.current)) return;
    liveTermRef.current?.focus();
  }, [focused, ready, error, readOnly, controlState]);

  useEffect(() => {
    if (xterm) return;
    let cancelled = false;
    void Promise.all([loadXterm(), connectPeer ? undefined : ensureTerminalOutputListener()])
      .then(([modules]) => {
        if (!cancelled) setXterm(modules);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(errorText(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [xterm, attempt, connectPeer]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host || !xterm) return;
    if (connectPeer) setReady(false);
    let termRef: Terminal | null = null;
    const disposables: IDisposable[] = [];
    let themeObserver: MutationObserver | null = null;
    let disposed = false;
    let attached = false;
    let ended = false;
    let viewer: ReturnType<typeof attachTerminalViewer> | undefined;
    let controls = true;
    let peer: ReturnType<typeof connectPairedShell> | undefined;
    let unsubscribe: (() => void) | undefined;
    let feedback: ReturnType<typeof terminalFeedback> | undefined;
    const release = () => {
      feedback?.dispose();
      feedback = undefined;
      peer?.release();
      unsubscribe?.();
      unsubscribe = undefined;
      if (!viewer) return;
      void viewer.release().catch((reason: unknown) => {
        if (errorText(reason) !== TERMINAL_GONE)
          notify({ tone: "error", message: errorText(reason) });
      });
      viewer = undefined;
    };
    const interrupt = (reason: unknown) => {
      if (disposed) return;
      attached = false;
      if (herdr || connectPeer) {
        release();
        setReady(false);
      }
      setError(errorText(reason));
      if (errorText(reason) === TERMINAL_GONE) gone.current?.();
    };
    try {
      const { Terminal, FitAddon, WebglAddon, ImageAddon } = xterm;
      const { fontFamily, fontSize } = terminalTypography(herdr);
      const palette = () => terminalTheme(herdr ? "terminal" : "panel");
      const term = new Terminal({
        fontFamily,
        fontSize,
        cursorBlink: true,
        cursorStyle: "bar",
        cursorWidth: 1,
        ...(herdr ? tuiGridOptions() : { scrollback: 5000, windowOptions: shellWindowOptions }),
        // Herdr images require an alpha-capable glyph atlas before open.
        allowTransparency: herdr && !connectPeer,
        // xterm's Unicode width provider and search decorations use its proposed API.
        allowProposedApi: true,
        theme: palette(),
        macOptionIsMeta: true,
        altClickMovesCursor: !herdr && !isMacPlatform(),
      });
      termRef = term;
      liveTermRef.current = term;
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.open(host);
      xterm.enableUnicode?.(term);
      let validGrid = !herdr;
      const safeFit = () => {
        if (!controls || disposed) return;
        try {
          validGrid = fitTerminalGrid(host, fit, herdr, !!connectPeer && !attached);
          if (validGrid) viewer?.syncSize();
        } catch {
          validGrid = false;
        }
      };
      const resize = terminalResizeReporter(
        herdr,
        !!connectPeer,
        () => {
          if (!controls || disposed || !validGrid || (herdr && host.closest(hiddenPanel))) return;
          if (attachOnly && (!attached || !host.getClientRects().length)) return;
          if (!peer && (connectPeer || !hasTerminalSession(id))) return;
          return terminalGrid(term, !connectPeer);
        },
        (grid) =>
          peer
            ? peer.resize(grid.cols, grid.rows)
            : terminalAPI.resize(id, grid.cols, grid.rows, ...pixelArgs(grid)),
        (reason) => {
          if (herdr || connectPeer) interrupt(reason);
        },
      );
      disposables.push({ dispose: resize.cancel });
      let waitingForGrid = false;
      const layout = () => {
        viewer?.refresh();
        if (ownsScreen()) appearance?.refresh();
        else nativeInput?.forget();
        if (waitingForGrid && !disposed) metrics.measure();
        safeFit();
        if (waitingForGrid && validGrid && !disposed) {
          waitingForGrid = false;
          void openSession();
        }
        resize.schedule();
      };
      const metrics = terminalFontMetrics(term, herdr, layout);
      disposables.push(metrics);
      loadTerminalRenderer(term, WebglAddon);
      try {
        if (ImageAddon) {
          const images = new ImageAddon(inlineImageOptions);
          term.loadAddon(images);
          if (typeof images.onImageAdded === "function") {
            let queued = false;
            disposables.push(
              images.onImageAdded(() => {
                if (queued) return;
                queued = true;
                queueMicrotask(() => {
                  queued = false;
                  if (!disposed) term.refresh(0, term.rows - 1);
                });
              }),
            );
          }
        }
        else console.warn("[terminal] inline-image addon unavailable");
      } catch (error) {
        console.warn("[terminal] inline-image addon failed to attach", error);
      }
      // A fresh native replay follows the ownership check on an attach-only open.
      const backlog = attachOnly || connectPeer ? "" : terminalBacklog(id);
      if (backlog) term.write(backlog);
      if (!connectPeer && !herdr)
        unsubscribe = subscribeTerminalOutput(id, (data, reset) => {
          if (reset) term.reset();
          term.write(data);
        });
      if (shell) {
        const stop = onTerminalClosed((closed) => {
          if (closed !== id || disposed || ended) return;
          ended = true;
          term.options.disableStdin = true;
          // Keep the final output selectable on the original attachment.
          if (!attached) interrupt(TERMINAL_GONE);
          attached = false;
        });
        disposables.push({ dispose: stop });
      }
      const request = () =>
        terminalAPI.open(id, cwd, term.cols, term.rows, !backlog, attachOnly, modeScope);
      const connect = () => {
        if (connectPeer) {
          peer = connectPeer((bytes, reset) => {
            if (disposed) return;
            if (reset) {
              appearance?.reset();
              nativeInput?.reset();
              term.reset();
            }
            term.write(bytes);
          }, interrupt);
          return peer.ready;
        }
        if (!herdr || !modeScope) return request();
        viewer = attachTerminalViewer(modeScope, id, request, {
          screen: term,
          visible: () => host.isConnected && !host.closest(hiddenPanel),
          control: (take) => {
            controls = take === null;
            term.options.disableStdin = !controls;
            setControlState(() => take);
            if (controls) {
              appearance?.refresh();
              safeFit();
              if (attached) resize.schedule();
            } else {
              inputQueue.clear();
              nativeInput?.forget();
              // A menu blocks measurement but leaves the same PTY grid in place.
              // Only a real transfer invalidates this viewer's last reported size.
              if (take !== "suspended") resize.cancel();
              feedback?.dismiss();
            }
          },
        });
        return viewer.ready;
      };
      const openSession = () =>
        connect()
          .then(() => {
            if (disposed || ended) return;
            attached = true;
            appearance?.refresh();
            if (!connectPeer) markTerminalOpened(id);
            resize.attached();
            setError(null);
            setReady(true);
          })
          .catch(interrupt);
      safeFit();
      void waitForLayout(fontFamily, fontSize).then(() => {
        if (disposed) return;
        metrics.measure();
        safeFit();
        waitingForGrid = herdr && !validGrid;
        if (!waitingForGrid) void openSession();
      });
      metrics.loaded();
      const ownsScreen = () =>
        controls && attached && !disposed && host.isConnected && !host.closest(hiddenPanel);
      if (!connectPeer) {
        disposables.push(
          ...localTerminalLinks(
            term,
            cwd,
            herdr ? "terminal" : shell ? "shells" : "legacy",
            ownsScreen,
          ),
        );
      }
      const inputQueue = createInputQueue({
        write: async (data) => {
          if (!controls) return;
          if ((connectPeer || attachOnly) && (!attached || disposed)) return;
          if (connectPeer) return peer?.input(data);
          return terminalAPI.write(id, data);
        },
        reopen: () => {
          if (shell) {
            receiveTerminalClosed(id);
            return Promise.reject(new Error(TERMINAL_GONE));
          }
          markTerminalClosed(id);
          if (attachOnly) {
            interrupt(TERMINAL_GONE);
            return Promise.reject(new Error(TERMINAL_GONE));
          }
          return openSession();
        },
        isSessionGone: (reason) => !connectPeer && String(reason).includes(TERMINAL_GONE),
        onWriteError: attachOnly || connectPeer ? interrupt : undefined,
      });
      const canType = () => ownsScreen() && !inputSuspended.current;
      const nativeInput = herdr ? herdrInput(term, canType, !connectPeer) : undefined;
      if (nativeInput) disposables.push(observeTerminalVisibility(host, layout), nativeInput);
      disposables.push(
        attachInputBridge(term, (data) => {
          if (!controls || inputSuspended.current || (attachOnly && host.closest(hiddenPanel)))
            return;
          inputQueue.send(nativeInput?.normalize(data) ?? data);
        }),
      );
      const screen = herdr && !connectPeer ? term.element?.querySelector(".xterm-screen") : null;
      disposables.push(observeTerminalSize(host, screen ?? undefined, layout));
      const appearance =
        herdr && term.parser
          ? terminalAppearance(term, (bytes) => void inputQueue.send(bytes), ownsScreen)
          : undefined;
      if (appearance) disposables.push(appearance);
      if (herdr && term.parser) {
        feedback = terminalFeedback(term, ownsScreen, connectPeer ? "paired" : "local");
      }
      themeObserver = new MutationObserver(() => {
        term.options.theme = palette();
        appearance?.changed();
        metrics.update();
      });
      themeObserver.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ["class", "style", "data-theme", "data-form-factor"],
      });
    } catch (reason: unknown) {
      setError(errorText(reason));
    }
    return () => {
      disposed = true;
      for (const disposable of disposables) disposable.dispose();
      themeObserver?.disconnect();
      if (termRef) {
        release();
        termRef.dispose();
        liveTermRef.current = null;
      }
    };
  }, [xterm, id, cwd, attempt, attachOnly, modeScope, herdr, connectPeer, shell]);

  const mayStage = shell && !cwd && !!focused && ready && !readOnly && !error;
  const staged = useQuickPrompt(id, hostRef, liveTermRef, mayStage);
  const view = (
    <div
      className="terminal-view"
      data-terminal-renderer={herdr ? "terminal" : undefined}
      onFocusCapture={onActivate}
      onPointerDownCapture={onActivate}
      onContextMenu={herdr ? (event) => event.preventDefault() : undefined}
    >
      <div
        ref={hostRef}
        onKeyDownCapture={find.onKeyDownCapture}
        className={cn(
          "terminal-host",
          takeControl && "overflow-auto",
          (!ready || readOnly) && "invisible",
        )}
        inert={readOnly || (!!connectPeer && !ready)}
        data-testid="terminal-host"
        hidden={Boolean(error)}
      />
      {find.view}
      {ready && !error && !copyMode && projection ? (
        <div className="absolute inset-0" onContextMenu={(event) => event.stopPropagation()}>
          {projection}
        </div>
      ) : null}
      {ready && !error && copyMode && onExitCopyMode ? (
        <TerminalCopyMode key={id} read={readScrollback} onExit={onExitCopyMode} />
      ) : null}
      {shell && error === TERMINAL_GONE ? (
        <EmptyState
          icon={SquareTerminal}
          title="This terminal has closed"
          action={{ label: "Close pane", onClick: onCloseTab }}
        />
      ) : error || !ready ? (
        <PaneLoading
          label="Loading the terminal"
          what="the terminal"
          error={error}
          onRetry={() => {
            setError(null);
            setAttempt((value) => value + 1);
          }}
        />
      ) : null}
    </div>
  );
  // Herdr handles right-click, selection and pane menus through xterm mouse reporting.
  return herdr ? (
    <>
      {takeControl && ready && !error && <TerminalMirrorBar onTakeControl={takeControl} />}
      {view}
    </>
  ) : (
    <>
      {staged}
      <TerminalContextMenu
        getTerminal={getTerminal}
        onFind={find.open}
        paneActions={find.open ? paneActions : undefined}
        cwd={connectPeer ? "" : cwd}
        onCloseTab={onCloseTab}
      >
        {view}
      </TerminalContextMenu>
    </>
  );
});
