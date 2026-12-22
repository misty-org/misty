import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Button,
  EmptyState,
  PluginDeclarativeRenderer,
  PluginSandboxFrame,
  Surface,
  Text,
  type PluginFrameHandle,
  type PluginFrameTheme,
  type PluginUiNode,
} from "@misty/ui";
import { invoke } from "@/shared/platform/native_invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { confirmAction } from "@/shared/lib/confirm_action";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { pluginEvent } from "@plugin-protocol/plugins/frames/plugin-protocol";
import { createPluginBridgeDispatcher } from "./bridge_rpc";
import { createComponentsHost } from "./components_host";
import { buildIframeDeclarativeHtml, createDeclarativeHydrateContext } from "./declarative_host";
import {
  clearPluginEventSubscriptions,
  createDefaultHostServices,
  dispatchPluginHostCall,
  registerPluginEventSink,
  type PluginHostServiceOptions,
} from "./host_api";
import type { PluginPanelEntry } from "./plugin_surfaces";

export interface PluginPanelHostProps {
  panel: PluginPanelEntry;
  /** Optional initial tree for tests or pre-rendered declarative panels. */
  initialTree?: PluginUiNode;
  hostContext?: PluginHostServiceOptions;
  onGuestEvent?: (callbackId: string, args: unknown[]) => void;
}

export function PluginPanelHost({
  panel,
  initialTree,
  hostContext,
  onGuestEvent,
}: PluginPanelHostProps) {
  const [tuiStatus, setTuiStatus] = useState<string>();
  const [tuiBusy, setTuiBusy] = useState(false);
  const [sandboxUrl, setSandboxUrl] = useState<string>();
  const [isolatedReady, setIsolatedReady] = useState(false);
  const [frameError, setFrameError] = useState<string>();
  const frameRef = useRef<PluginFrameHandle>(null);

  const documentId = useMemo(() => `doc:${panel.panelKey}`, [panel.panelKey]);
  const componentsHost = useMemo(() => createComponentsHost(documentId), [documentId]);
  const [uiState, setUiState] = useState<{ tree: PluginUiNode | null; error?: string }>(() => ({
    tree: initialTree ?? null,
  }));

  useEffect(() => {
    if (initialTree !== undefined) {
      const res = componentsHost.handleGuestMessage({
        evt: "ui.render",
        document: documentId,
        revision: 1,
        tree: initialTree,
      });
      setUiState({ tree: res.state.tree, error: res.state.error });
    }
  }, [componentsHost, documentId, initialTree]);

  const tauriDesktop = hasTauriInternals();
  const frameId = useMemo(() => `panel:${panel.panelKey}`, [panel.panelKey]);

  useEffect(() => {
    if ((panel.ui !== "html" && panel.ui !== "components") || !tauriDesktop) return;
    let active = true;
    const isComponents = panel.ui === "components";
    void invoke<string>("plugin_stage_bundle", {
      installId: panel.pluginKey,
      assets: panel.assets,
    })
      .then((url) => {
        if (active) setSandboxUrl(url);
      })
      .catch(() => undefined);
    void invoke<string>("plugin_frame_open", {
      frameId,
      installId: panel.pluginKey,
      entry: panel.entry,
      whenHidden: panel.whenHidden,
      x: 0,
      y: 0,
      width: isComponents ? 1 : 600,
      height: isComponents ? 1 : 400,
      visible: !isComponents,
      assets: panel.assets,
      surface: "panel",
      declarative: isComponents,
      documentId: isComponents ? documentId : undefined,
    })
      .then(() => {
        if (active) setIsolatedReady(true);
      })
      .catch(() => {
        if (active) setIsolatedReady(false);
      });
    return () => {
      active = false;
      void invoke("plugin_frame_close", { frameId }).catch(() => undefined);
    };
  }, [panel, frameId, documentId, tauriDesktop]);

  const handleOpenExternal = useCallback(
    async (href: string): Promise<boolean> => {
      const ok = await confirmAction(`${panel.pluginName} wants to open ${href}.`);
      if (ok) await openExternalLink(href);
      return ok;
    },
    [panel.pluginName],
  );

  const handleBoundsChange = useCallback(
    (rect: { x: number; y: number; width: number; height: number }) => {
      if (!isolatedReady) return;
      void invoke("plugin_frame_bounds", {
        frameId,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
      }).catch(() => undefined);
    },
    [frameId, isolatedReady],
  );

  const sendToGuest = useCallback(
    (message: unknown) => {
      if (tauriDesktop && isolatedReady) {
        void invoke("plugin_frame_post", { frameId, message }).catch(() => undefined);
      } else {
        frameRef.current?.postMessage(message);
      }
    },
    [tauriDesktop, isolatedReady, frameId],
  );

  const handleFrameMessage = useCallback(
    (msg: unknown) => {
      if (panel.ui === "components") {
        const res = componentsHost.handleGuestMessage(msg);
        setUiState({ tree: res.state.tree, error: res.state.error });
        if (res.hydrateNeeded) {
          sendToGuest(
            pluginEvent(
              "ui.hydrate",
              componentsHost.createHydrateMessage(createDeclarativeHydrateContext(panel)),
            ),
          );
        }
        if (res.ack) sendToGuest(pluginEvent("ui.ack", res.ack));
        return;
      }
      if (
        msg &&
        typeof msg === "object" &&
        (msg as { method?: string }).method === "shell.openExternal"
      ) {
        const url = (msg as { params?: { url?: string } }).params?.url;
        if (typeof url === "string") void handleOpenExternal(url);
      }
    },
    [panel, componentsHost, handleOpenExternal, sendToGuest],
  );

  const hostServices = useMemo(
    () =>
      createDefaultHostServices({
        scope: hostContext?.scope,
        libraryScope: hostContext?.libraryScope,
        workspaceId: hostContext?.workspaceId,
        spaceId: hostContext?.spaceId,
      }),
    [hostContext?.scope, hostContext?.libraryScope, hostContext?.workspaceId, hostContext?.spaceId],
  );

  useEffect(() => {
    if ((panel.ui !== "html" && panel.ui !== "components") || !tauriDesktop || !isolatedReady)
      return;
    let alive = true;
    const disposeSink = registerPluginEventSink(frameId, (event, payload) => {
      void invoke("plugin_frame_post", {
        frameId,
        message: pluginEvent(event, payload),
      }).catch(() => undefined);
    });
    const dispatch = createPluginBridgeDispatcher({
      frameId,
      onRequest: async (req) =>
        dispatchPluginHostCall(req.method, req.params, {
          installId: panel.pluginKey,
          pluginName: panel.pluginName,
          frameId,
          surface: "panel",
          userActivation: Boolean(req.userActivation),
          // Rust bridge.rs has already enforced OS-persisted consent capabilities for isolated frames.
          hasCapability: () => true,
          services: hostServices,
        }),
      onEvent: (evt) => {
        handleFrameMessage(evt);
      },
    });
    const pending = listen<unknown>("misty://plugin-bridge", (event) => {
      if (!alive) return;
      void dispatch(event.payload);
    });
    return () => {
      alive = false;
      disposeSink();
      clearPluginEventSubscriptions(frameId);
      void pending.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [
    panel.ui,
    panel.pluginKey,
    panel.pluginName,
    tauriDesktop,
    isolatedReady,
    frameId,
    handleFrameMessage,
    hostServices,
  ]);

  const handleThemeChange = useCallback(
    (theme: PluginFrameTheme) => {
      if (!isolatedReady) return;
      void invoke("plugin_frame_post", {
        frameId,
        message: { type: "theme.changed", theme },
      }).catch(() => undefined);
    },
    [frameId, isolatedReady],
  );

  if (panel.ui === "tui") {
    const launch = async () => {
      setTuiBusy(true);
      setFrameError(undefined);
      try {
        const targetPlugin = panel.hostPluginName ?? panel.pluginKey;
        await invoke<string>("host_plugin_invoke", {
          name: targetPlugin,
          method: `pane:${panel.id}`,
          paramsJson: JSON.stringify({ placement: panel.placement, command: panel.command }),
        });
        setTuiStatus(`Launched ${panel.title} (${panel.command.join(" ")}).`);
      } catch (err) {
        setFrameError(err instanceof Error ? err.message : String(err));
      } finally {
        setTuiBusy(false);
      }
    };
    return (
      <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-3 p-4">
        <Text size="title" weight="semibold" tone="bright">
          {panel.title}
        </Text>
        <Text size="meta" tone="muted" wrap>
          Herdr TUI pane, placement {panel.placement}, command {panel.command.join(" ")}
        </Text>
        <div>
          <Button variant="primary" disabled={tuiBusy} onClick={() => void launch()}>
            Launch in Shell
          </Button>
        </div>
        {tuiStatus && (
          <Text size="meta" tone="added" role="status">
            {tuiStatus}
          </Text>
        )}
        {frameError && (
          <Text size="meta" tone="danger" role="alert">
            {frameError}
          </Text>
        )}
      </Surface>
    );
  }

  if (panel.ui === "components") {
    const entrySource = panel.assets[panel.entry];
    const iframeHtml = entrySource
      ? buildIframeDeclarativeHtml(documentId, entrySource)
      : undefined;
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-2">
        <PluginSandboxFrame
          hidden
          title={panel.title}
          mode={isolatedReady ? "isolated" : "iframe"}
          isolatedAvailable={isolatedReady}
          sandboxUrl={sandboxUrl}
          html={iframeHtml}
          onMessage={handleFrameMessage}
          frameRef={frameRef}
        />
        {uiState.error && (
          <Text size="meta" tone="danger" role="alert" className="px-3 pt-2">
            {uiState.error}
          </Text>
        )}
        {uiState.tree ? (
          <PluginDeclarativeRenderer
            tree={uiState.tree}
            onEvent={(callbackId, args) => {
              onGuestEvent?.(callbackId, args);
              sendToGuest(
                pluginEvent("ui.event", componentsHost.createEventMessage(callbackId, args)),
              );
            }}
            onOpenExternal={(href) => void handleOpenExternal(href)}
          />
        ) : (
          <EmptyState
            title={panel.title}
            line="Waiting for this components panel to render its view."
          />
        )}
      </div>
    );
  }

  return (
    <PluginSandboxFrame
      title={panel.title}
      mode={isolatedReady ? "isolated" : "iframe"}
      isolatedAvailable={isolatedReady}
      sandboxUrl={sandboxUrl}
      html={panel.assets[panel.entry]}
      onBoundsChange={handleBoundsChange}
      onMessage={handleFrameMessage}
      onThemeChange={handleThemeChange}
      frameRef={frameRef}
    />
  );
}
