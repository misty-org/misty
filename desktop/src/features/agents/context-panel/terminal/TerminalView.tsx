import type { IDisposable, Terminal } from "@xterm/xterm";
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { cn, EmptyState, PaneLoading } from "@misty/ui";
import { SquareTerminal } from "lucide-react";
import { errorText } from "@/features/agents/context-panel/project_api";
import { readTypographyPrefs, typographyChangedEvent } from "@/features/app-windows/core";
import { useTerminalFind } from "./TerminalFind";
import {
  shellWindowOptions,
  inlineImageOptions,
  loadTerminalRenderer,
  observeTerminalSize,
  terminalFontMetrics,
  terminalGrid,
  terminalResizeReporter,
  terminalTypography,
} from "./terminal_rendering";
import { terminalTheme } from "@/shared/lib/terminal/appearance";
import { canFocusPane, hiddenPanel, waitForLayout } from "./terminal_dom";
import type { connectPairedShell } from "./paired_terminal";
import { attachInputBridge } from "./input_bridge";
import { createInputQueue } from "@misty/work/terminal/input_queue";
import { isMacPlatform } from "./links";
import { localTerminalLinks } from "./local_links";
import { scanTerminalOutputForPorts } from "./terminal_ports";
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

/** How long typing waits for a new shell's prompt. */
const PROMPT_WAIT_MS = 2000;

// eslint-disable-next-line no-control-regex -- a terminal answers with escape sequences
const queryReply = /^\x1b(?:\[[\d;?]*[cRnSt]|\](?:10|11);)/;

function isTerminalQueryReply(data: string): boolean {
  return queryReply.test(data);
}

export const TerminalView = memo(function TerminalView({
  id,
  cwd,
  onCloseTab,
  paneActions,
  onGone,
  attachOnly = false,
  modeScope,
  connectPeer,
  focused,
  copyMode = false,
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
  focused?: boolean;
  copyMode?: boolean;
  onExitCopyMode?: () => void;
  onActivate?: () => void;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const gone = useRef(onGone);
  useLayoutEffect(() => {
    gone.current = onGone;
  }, [onGone]);
  const shell = attachOnly && !!modeScope && !connectPeer;
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(() => !attachOnly && Boolean(terminalBacklog(id)));
  const [attempt, setAttempt] = useState(0);
  const [xterm, setXterm] = useState<XtermModules | null>(null);
  const liveTermRef = useRef<Terminal | null>(null);
  const inputSuspended = useRef(false);
  const wantsFocus = useRef(false);
  const find = useTerminalFind(
    hostRef,
    liveTermRef,
    shell && !copyMode,
    ready && !copyMode && !connectPeer && !error,
    id,
  );
  useShellShortcuts(hostRef, liveTermRef, shell && ready && !error && !copyMode, {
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
    inputSuspended.current = copyMode;
    wantsFocus.current = !!focused && !copyMode;
    if (!(focused || returning) || !ready || error || copyMode) return;
    if (!hostRef.current || !canFocusPane(hostRef.current)) return;
    liveTermRef.current?.focus();
  }, [focused, ready, error, copyMode]);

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
    // Typing waits in `early` until the shell can take it.
    let early = "";
    let answers = "";
    let starting = shell;
    let peer: ReturnType<typeof connectPairedShell> | undefined;
    let unsubscribe: (() => void) | undefined;
    const release = () => {
      peer?.release();
      unsubscribe?.();
      unsubscribe = undefined;
    };
    const interrupt = (reason: unknown) => {
      if (disposed) return;
      attached = false;
      early = "";
      if (connectPeer) {
        release();
        setReady(false);
      }
      setError(errorText(reason));
      if (errorText(reason) === TERMINAL_GONE) gone.current?.();
    };
    try {
      const { Terminal, FitAddon, WebglAddon, ImageAddon } = xterm;
      const { fontFamily, fontSize } = terminalTypography();
      const typo = readTypographyPrefs();
      const effectiveFont =
        typo.terminalFont && typo.terminalFont !== "system"
          ? `"${typo.terminalFont}", ${fontFamily}`
          : fontFamily;
      const palette = () => terminalTheme("panel");
      const term = new Terminal({
        fontFamily: effectiveFont,
        fontSize: typo.terminalFontSize ?? fontSize,
        cursorBlink: typo.cursorBlink,
        cursorStyle: typo.cursorStyle,
        cursorWidth: 1,
        scrollback: 5000,
        windowOptions: shellWindowOptions,
        // xterm's Unicode width provider and search decorations use its proposed API.
        allowProposedApi: true,
        theme: palette(),
        macOptionIsMeta: true,
        altClickMovesCursor: !isMacPlatform(),
      });
      termRef = term;
      liveTermRef.current = term;
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.open(host);
      if (shell && wantsFocus.current && canFocusPane(host)) term.focus();
      xterm.enableUnicode?.(term);
      let validGrid = true;
      const safeFit = () => {
        if (disposed) return;
        try {
          fit.fit();
          validGrid = true;
        } catch {
          validGrid = false;
        }
      };
      const resize = terminalResizeReporter(
        () => {
          if (disposed || !validGrid) return;
          if (attachOnly && (!attached || !host.getClientRects().length)) return;
          if (!peer && (connectPeer || !hasTerminalSession(id))) return;
          return terminalGrid(term);
        },
        (grid) =>
          peer
            ? peer.resize(grid.cols, grid.rows)
            : terminalAPI.resize(id, grid.cols, grid.rows, grid.pixelWidth, grid.pixelHeight),
        (reason) => {
          if (connectPeer) interrupt(reason);
        },
      );
      disposables.push({ dispose: resize.cancel });
      const layout = () => {
        safeFit();
        resize.schedule();
      };
      const metrics = terminalFontMetrics(term, layout);
      disposables.push(metrics);
      const onTypoChange = () => {
        if (disposed) return;
        const next = readTypographyPrefs();
        term.options.fontFamily =
          next.terminalFont && next.terminalFont !== "system"
            ? `"${next.terminalFont}", ${fontFamily}`
            : fontFamily;
        term.options.fontSize = next.terminalFontSize ?? fontSize;
        term.options.cursorStyle = next.cursorStyle;
        term.options.cursorBlink = next.cursorBlink;
        metrics.measure();
        metrics.loaded();
        layout();
      };
      window.addEventListener(typographyChangedEvent, onTypoChange);
      disposables.push({
        dispose: () => window.removeEventListener(typographyChangedEvent, onTypoChange),
      });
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
        } else console.warn("[terminal] inline-image addon unavailable");
      } catch (error) {
        console.warn("[terminal] inline-image addon failed to attach", error);
      }
      // A fresh native replay follows the ownership check on an attach-only open.
      const backlog = attachOnly || connectPeer ? "" : terminalBacklog(id);
      if (backlog) {
        term.write(backlog);
        scanTerminalOutputForPorts(id, backlog);
      }
      if (!connectPeer)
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
      const request = () => {
        const grid = terminalGrid(term);
        return terminalAPI.open(
          id,
          cwd,
          grid.cols,
          grid.rows,
          !backlog,
          attachOnly,
          modeScope,
          grid.pixelWidth,
          grid.pixelHeight,
        );
      };
      const connect = () => {
        if (connectPeer) {
          peer = connectPeer((bytes, reset) => {
            if (disposed) return;
            if (reset) term.reset();
            term.write(bytes);
          }, interrupt);
          return peer.ready;
        }
        return request();
      };
      const takeTyping = () => {
        starting = false;
        answers = "";
        if (early && attached && !disposed) void inputQueue.send(early);
        early = "";
      };
      const sendAnswers = () => {
        if (answers && attached && !disposed) void inputQueue.send(answers);
        answers = "";
      };
      const whenPromptIsReady = () => {
        if (!starting) return;
        // What a shell runs as it starts can throw away typing. Shells turn this mode on when
        // their prompt can take it, and one that never does gets the typing a little later.
        // Whoever asked the terminal something before the prompt has ended, so its answers go too.
        const parsed = () => {
          if (!starting) return;
          if (term.modes.bracketedPasteMode) takeTyping();
          else sendAnswers();
        };
        disposables.push(term.onWriteParsed(parsed));
        const timer = setTimeout(takeTyping, PROMPT_WAIT_MS);
        disposables.push({ dispose: () => clearTimeout(timer) });
        parsed();
      };
      const openSession = () =>
        connect()
          .then(() => {
            if (disposed || ended) return;
            attached = true;
            if (!connectPeer) markTerminalOpened(id);
            whenPromptIsReady();
            resize.schedule();
            setError(null);
            setReady(true);
          })
          .catch(interrupt);
      safeFit();
      void waitForLayout(fontFamily, fontSize).then(() => {
        if (disposed) return;
        metrics.measure();
        safeFit();
        void openSession();
      });
      metrics.loaded();
      const ownsScreen = () =>
        attached && !disposed && host.isConnected && !host.closest(hiddenPanel);
      if (!connectPeer) {
        disposables.push(...localTerminalLinks(term, cwd, shell ? "shells" : "legacy", ownsScreen));
      }
      const inputQueue = createInputQueue({
        write: async (data) => {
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
      disposables.push(
        attachInputBridge(term, (data) => {
          if (inputSuspended.current || (attachOnly && host.closest(hiddenPanel))) return;
          if (starting && !ended) {
            if (data === "\x03" || isTerminalQueryReply(data)) {
              if (attached) void inputQueue.send(data);
            } else if (data.startsWith("\x1b") && !data.startsWith("\x1b[200~")) {
              // An arrow key or other escape sequence before the prompt is ready.
              if (!answers) setTimeout(sendAnswers, 100);
              answers += data;
            } else early += data;
            return;
          }
          inputQueue.send(data);
        }),
      );
      disposables.push(observeTerminalSize(host, layout));
      themeObserver = new MutationObserver(() => {
        term.options.theme = palette();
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
  }, [xterm, id, cwd, attempt, attachOnly, modeScope, connectPeer, shell, getTerminal]);

  const mayStage = shell && !cwd && !!focused && ready && !copyMode && !error;
  const staged = useQuickPrompt(id, hostRef, liveTermRef, mayStage);
  const view = (
    <div className="terminal-view" onFocusCapture={onActivate} onPointerDownCapture={onActivate}>
      <div
        ref={hostRef}
        onKeyDownCapture={find.onKeyDownCapture}
        className={cn(
          "terminal-host",
          // A new shell takes typing before it shows, and an invisible element can't have focus.
          copyMode || (!ready && !shell) ? "invisible" : !ready && "opacity-0",
        )}
        inert={copyMode || (!!connectPeer && !ready)}
        data-testid="terminal-host"
        hidden={Boolean(error)}
      />
      {find.view}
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
  return (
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
