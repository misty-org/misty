import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { AppWindow, Maximize2, Minimize2, RotateCw } from "lucide-react";
import {
  Button,
  IconButton,
  OverflowFadeText,
  Surface,
  Text,
  WorkspaceOverlay,
} from "@misty-ui/desktop";
import {
  mountMcpApp,
  type McpAppDisplayMode,
  type McpAppResourceMeta,
  type McpAppTool,
  type McpAppView,
  type McpAppsServer,
  type McpCallToolResult,
} from "@misty/agent-kit/mcp-apps";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { hostTheme } from "./appHostTheme";

const INLINE_MIN_HEIGHT = 160;
const INLINE_MAX_HEIGHT = 640;

type MoveBeforeCapable = Element & {
  moveBefore?: (node: Node, child: Node | null) => void;
};

/**
 * Moves a live DOM subtree containing an iframe to `target` without reloading the
 * iframe when Chromium/CEF's atomic `Element.prototype.moveBefore` is available.
 * Returns `true` if moved atomically without reload, `false` if a fallback append was used.
 */
function moveLiveSlot(target: HTMLElement, slot: HTMLElement): boolean {
  if (slot.parentElement === target) return true;
  const capable = target as MoveBeforeCapable;
  if (typeof capable.moveBefore === "function") {
    try {
      capable.moveBefore(slot, null);
      return true;
    } catch {
      // Fall through to standard appendChild if moveBefore rejects.
    }
  }
  target.appendChild(slot);
  return false;
}

/**
 * Only permit a sandbox proxy URL on a distinct origin (such as `http://misty-view.localhost/sandbox?...`).
 * Never allow same-origin proxy URLs that could expose Tauri IPC to untrusted app HTML.
 */
function safeSandboxProxyUrl(raw: string | undefined): string | undefined {
  if (!raw || !raw.trim()) return undefined;
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return undefined;
    if (typeof window !== "undefined" && parsed.origin === window.location.origin) {
      return undefined;
    }
    return parsed.href;
  } catch {
    return undefined;
  }
}

export interface McpAppSandboxFrameProps {
  serverLabel: string;
  title: string;
  uri: string;
  html: string;
  meta: McpAppResourceMeta | null;
  /** Isolated proxy URL from Rust (`http://misty-view.localhost/sandbox?...`). Omit for direct `sandbox="allow-scripts"` srcdoc mode. */
  sandboxUrl?: string;
  server: McpAppsServer;
  tool: McpAppTool;
  toolInput: Record<string, unknown>;
  toolResult?: McpCallToolResult;
  /** Optional hook to refetch app HTML from the server on reload. */
  onReload?: () => void;
  /** Reason string passed to `view.close(...)` on unmount. */
  closeReason?: string;
}

export function McpAppSandboxFrame({
  serverLabel,
  title,
  uri,
  html,
  meta,
  sandboxUrl,
  server,
  tool,
  toolInput,
  toolResult,
  onReload,
  closeReason = "The step was closed.",
}: McpAppSandboxFrameProps) {
  const inlineHostRef = useRef<HTMLDivElement>(null);
  const fullscreenHostRef = useRef<HTMLDivElement>(null);
  const slotRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<McpAppView | null>(null);

  const [fullscreen, setFullscreen] = useState(false);
  const [generation, setGeneration] = useState(0);
  const [inlineHeight, setInlineHeight] = useState<number>(INLINE_MIN_HEIGHT);
  const [runtimeError, setRuntimeError] = useState<string | null>(null);

  const serverRef = useRef(server);
  serverRef.current = server;
  const latestDataRef = useRef({ toolInput, toolResult });
  latestDataRef.current = { toolInput, toolResult };
  const fullscreenRef = useRef(fullscreen);
  fullscreenRef.current = fullscreen;

  const validatedProxy = safeSandboxProxyUrl(sandboxUrl);

  const getSlot = (): HTMLDivElement | null => {
    if (typeof document === "undefined") return null;
    if (!slotRef.current) {
      const div = document.createElement("div");
      div.className = "h-full w-full";
      slotRef.current = div;
    }
    return slotRef.current;
  };

  const syncDimensions = useCallback(() => {
    const view = viewRef.current;
    if (!view) return;
    const isFull = fullscreenRef.current;
    const host = isFull ? fullscreenHostRef.current : inlineHostRef.current;
    if (!host) return;
    const width = host.clientWidth || undefined;
    if (isFull) {
      const height = host.clientHeight || undefined;
      if (view.frame) {
        view.frame.style.height = "100%";
        view.frame.style.maxHeight = "";
      }
      view.setHostContext({
        displayMode: "fullscreen",
        containerDimensions: { width, height },
      });
    } else {
      if (view.frame) {
        view.frame.style.maxHeight = `${INLINE_MAX_HEIGHT}px`;
      }
      view.setHostContext({
        displayMode: "inline",
        containerDimensions: { width, maxHeight: INLINE_MAX_HEIGHT },
      });
    }
  }, []);

  // Mount the live sandboxed MCP App inside the persistent slot element.
  useEffect(() => {
    const inlineHost = inlineHostRef.current;
    const slot = getSlot();
    if (!inlineHost || !slot) return;

    const targetHost =
      fullscreenRef.current && fullscreenHostRef.current ? fullscreenHostRef.current : inlineHost;
    if (slot.parentElement !== targetHost) {
      targetHost.appendChild(slot);
    }
    slot.replaceChildren();
    setRuntimeError(null);

    const dimensions = () => ({
      width: targetHost.clientWidth || undefined,
      ...(fullscreenRef.current
        ? { height: targetHost.clientHeight || undefined }
        : { maxHeight: INLINE_MAX_HEIGHT }),
    });

    const view = mountMcpApp({
      container: slot,
      server: {
        callTool: (params) => serverRef.current.callTool(params),
        readResource: (params) => serverRef.current.readResource(params),
      },
      resource: { uri, html, meta: meta ?? {} },
      tool,
      toolInput: latestDataRef.current.toolInput,
      toolResult: latestDataRef.current.toolResult,
      title,
      ...(validatedProxy ? { sandbox: { url: validatedProxy } } : {}),
      hostInfo: { name: "Misty", version: "1" },
      hostContext: {
        ...hostTheme(),
        platform: "desktop",
        displayMode: fullscreenRef.current ? "fullscreen" : "inline",
        availableDisplayModes: ["inline", "fullscreen"],
        locale: navigator.language,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        containerDimensions: dimensions(),
      },
      onDisplayMode: (requested: McpAppDisplayMode) => {
        if (requested === "fullscreen") {
          setFullscreen(true);
          return "fullscreen";
        }
        setFullscreen(false);
        return "inline";
      },
      onSize: (size) => {
        if (typeof size.height === "number" && Number.isFinite(size.height)) {
          const clamped = Math.min(
            INLINE_MAX_HEIGHT,
            Math.max(INLINE_MIN_HEIGHT, Math.ceil(size.height)),
          );
          setInlineHeight(clamped);
          if (!fullscreenRef.current && view.frame) {
            view.frame.style.height = `${clamped}px`;
          }
        }
      },
      onOpenLink: (url) => openExternalLink(url),
      onError: (cause) => {
        setRuntimeError(cause.message || "The app encountered an unexpected error.");
      },
    });

    // Enforce strict sandbox="allow-scripts" (never allow-same-origin) on direct srcdoc frames.
    if (view.frame) {
      if (!validatedProxy) {
        view.frame.setAttribute("sandbox", "allow-scripts");
      }
      view.frame.style.minHeight = `${INLINE_MIN_HEIGHT}px`;
      if (fullscreenRef.current) {
        view.frame.style.height = "100%";
      }
    }

    viewRef.current = view;

    const sized =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(() => {
            syncDimensions();
          })
        : null;
    sized?.observe(targetHost);

    const themed =
      typeof MutationObserver !== "undefined"
        ? new MutationObserver(() => view.setHostContext(hostTheme()))
        : null;
    themed?.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["style", "data-theme-mode"],
    });

    return () => {
      sized?.disconnect();
      themed?.disconnect();
      viewRef.current = null;
      void view.close(closeReason);
    };
  }, [uri, html, meta, tool, title, validatedProxy, generation, closeReason, syncDimensions]);

  // Reparent the live slot cleanly between inline and fullscreen overlay preserving state.
  useLayoutEffect(() => {
    const slot = slotRef.current;
    const inlineHost = inlineHostRef.current;
    if (!slot || !inlineHost) return;
    const target = fullscreen ? fullscreenHostRef.current : inlineHost;
    if (!target || slot.parentElement === target) return;

    const preserved = moveLiveSlot(target, slot);
    if (!preserved) {
      // Fallback for engines without Element.prototype.moveBefore: re-initialize cleanly.
      setGeneration((prev) => prev + 1);
      return;
    }
    syncDimensions();
  }, [fullscreen, syncDimensions]);

  const handleReload = () => {
    setRuntimeError(null);
    if (onReload) {
      onReload();
    } else {
      setGeneration((prev) => prev + 1);
    }
  };

  const distinctTitle =
    title && title.trim().toLowerCase() !== serverLabel.trim().toLowerCase() ? title : null;

  const headerContent = (
    <div className="flex min-w-0 items-center gap-2">
      <Text as="span" bare tone="muted" className="flex shrink-0">
        <AppWindow aria-hidden="true" />
      </Text>
      <Text as="span" size="control" weight="medium" className="min-w-0">
        <OverflowFadeText>{serverLabel}</OverflowFadeText>
      </Text>
      {distinctTitle ? (
        <Text as="span" size="meta" tone="muted" className="min-w-0">
          <OverflowFadeText>{distinctTitle}</OverflowFadeText>
        </Text>
      ) : null}
    </div>
  );

  return (
    <>
      <Surface tone="none" edge="hairline" radius="lg" className="w-full overflow-hidden">
        <div className="flex items-center justify-between gap-2 border-b border-edge px-3 py-1.5">
          {headerContent}
          <div className="flex shrink-0 items-center gap-1">
            <IconButton label="Reload app" onClick={handleReload}>
              <RotateCw />
            </IconButton>
            <IconButton label="Open full screen" onClick={() => setFullscreen(true)}>
              <Maximize2 />
            </IconButton>
          </div>
        </div>
        {runtimeError ? (
          <div className="flex items-center justify-between gap-2 border-b border-edge px-3 py-2">
            <Text size="meta" tone="danger" role="alert" wrap>
              {runtimeError}
            </Text>
            <Button size="sm" variant="secondary" icon={RotateCw} onClick={handleReload}>
              Reload
            </Button>
          </div>
        ) : null}
        <div
          ref={inlineHostRef}
          className="w-full"
          style={fullscreen ? { minHeight: inlineHeight } : undefined}
        />
      </Surface>

      <WorkspaceOverlay
        open={fullscreen}
        ariaLabel={`${serverLabel} full screen`}
        size="full"
        onClose={() => setFullscreen(false)}
      >
        <div className="flex h-full min-h-0 w-full flex-col overflow-hidden">
          <div className="flex shrink-0 items-center justify-between gap-2 border-b border-edge px-3 py-2">
            {headerContent}
            <div className="flex shrink-0 items-center gap-1">
              <IconButton label="Reload app" onClick={handleReload}>
                <RotateCw />
              </IconButton>
              <IconButton label="Exit full screen" onClick={() => setFullscreen(false)}>
                <Minimize2 />
              </IconButton>
            </div>
          </div>
          {runtimeError ? (
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-edge px-3 py-2">
              <Text size="meta" tone="danger" role="alert" wrap>
                {runtimeError}
              </Text>
              <Button size="sm" variant="secondary" icon={RotateCw} onClick={handleReload}>
                Reload
              </Button>
            </div>
          ) : null}
          <div ref={fullscreenHostRef} className="min-h-0 flex-1 overflow-hidden" />
        </div>
      </WorkspaceOverlay>
    </>
  );
}
