import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AgentPulse,
  Badge,
  PluginCustomEditorShell,
  PluginSandboxFrame,
  type PluginFrameHandle,
  type PluginFrameTheme,
} from "@misty/ui";
import { invoke } from "@/shared/platform/native_invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { createPluginBridgeDispatcher } from "./bridge_rpc";
import { createCustomEditorSession } from "./custom_editor_session";
import {
  clearPluginEventSubscriptions,
  createDefaultHostServices,
  dispatchPluginHostCall,
  registerPluginEventSink,
  type PluginHostServiceOptions,
} from "./host_api";
import type { PluginCustomEditorEntry } from "./plugin_surfaces";

const PACE_STORAGE_KEY = "misty.agent_pace_mode";

function readPaceFast(): boolean {
  try {
    return (
      typeof window !== "undefined" && window.localStorage.getItem(PACE_STORAGE_KEY) === "fast"
    );
  } catch {
    return false;
  }
}

export interface PluginCustomEditorViewProps {
  editor: PluginCustomEditorEntry;
  filePath: string;
  content: string;
  readOnly?: boolean;
  active: boolean;
  isolatedAvailable?: boolean;
  source: ReactNode;
  hostContext?: PluginHostServiceOptions;
  activeAgents?: readonly { id: string; name: string }[];
  onChange: (next: string) => void;
  onSave?: () => void | Promise<void>;
  onToggleSource: (showSource: boolean) => void;
}

export function PluginCustomEditorView({
  editor,
  filePath,
  content,
  readOnly = false,
  active,
  isolatedAvailable,
  source,
  hostContext,
  activeAgents = [],
  onChange,
  onSave,
  onToggleSource,
}: PluginCustomEditorViewProps) {
  const [errorBanner, setErrorBanner] = useState<string>();
  const [paused, setPaused] = useState(false);
  const [fastMode, setFastMode] = useState(readPaceFast);
  const [canUndo, setCanUndo] = useState(false);
  const [sandboxUrl, setSandboxUrl] = useState<string>();
  const [nativeReady, setNativeReady] = useState(false);
  const frameRef = useRef<PluginFrameHandle>(null);

  const session = useMemo(
    () =>
      createCustomEditorSession({
        filePath,
        initialContent: content,
        contentKind: editor.contentKind,
        readOnly,
        onApply: (next) => {
          onChange(next);
        },
      }),
    // Recreate session only when the file or editor identity changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [filePath, editor.editorKey, editor.contentKind],
  );

  useEffect(() => {
    session.setReadOnly(readOnly);
  }, [session, readOnly]);

  const effectiveIsolated = isolatedAvailable ?? (hasTauriInternals() && nativeReady);
  const frameId = useMemo(
    () => `editor:${editor.editorKey}:${session.fileName}`,
    [editor.editorKey, session.fileName],
  );

  const postToFrame = useCallback(
    (message: unknown) => {
      if (hasTauriInternals() && nativeReady) {
        void invoke("plugin_frame_post", { frameId, message }).catch(() => undefined);
      } else {
        frameRef.current?.postMessage(message);
      }
    },
    [frameId, nativeReady],
  );

  useEffect(() => {
    const version = session.syncExternal(content);
    postToFrame({ type: "editor.sync", content, version });
  }, [session, content, postToFrame]);

  useEffect(() => {
    if (!active || !hasTauriInternals()) return;
    let live = true;
    void invoke<string>("plugin_stage_bundle", {
      installId: editor.pluginKey,
      assets: editor.assets,
    })
      .then((url) => {
        if (live) setSandboxUrl(url);
      })
      .catch(() => undefined);
    void invoke<string>("plugin_frame_open", {
      frameId,
      installId: editor.pluginKey,
      entry: editor.contribution.entry,
      whenHidden: "close",
      x: 0,
      y: 0,
      width: 600,
      height: 400,
      visible: true,
      assets: editor.assets,
      surface: "editor",
    })
      .then(() => {
        if (live) setNativeReady(true);
      })
      .catch(() => {
        if (live) setNativeReady(false);
      });
    return () => {
      live = false;
      void invoke("plugin_frame_close", { frameId }).catch(() => undefined);
    };
  }, [active, editor, frameId]);

  const handleMessage = useCallback(
    (msg: unknown) => {
      if (!msg || typeof msg !== "object" || Array.isArray(msg)) return;
      const rec = msg as Record<string, unknown>;
      if (rec.type === "editor.ready") {
        postToFrame(session.initMessage());
        return;
      }
      if (rec.type === "editor.save") {
        void onSave?.();
        return;
      }
      if (rec.type === "editor.edit") {
        if (paused) {
          setErrorBanner("Agent and frame edits are paused.");
          return;
        }
        const baseVersion = typeof rec.baseVersion === "number" ? rec.baseVersion : -1;
        const nextContent = typeof rec.content === "string" ? rec.content : "";
        const result = session.applyEdit({ baseVersion, content: nextContent });
        setCanUndo(session.canUndo());
        if (!result.ok) {
          const message =
            result.code === "conflict"
              ? "Document changed elsewhere (version conflict). Reload or switch to Source."
              : result.code === "too_large"
                ? "Edit rejected: document exceeds the 8 MB limit."
                : "This file is read-only.";
          setErrorBanner(message);
          postToFrame({ type: "editor.ack", ...result });
          return;
        }
        setErrorBanner(undefined);
        postToFrame({ type: "editor.ack", ...result });
      }
    },
    [session, paused, onSave, postToFrame],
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
    if (!active || !hasTauriInternals() || !nativeReady) return;
    let alive = true;
    const disposeSink = registerPluginEventSink(frameId, (event, payload) => {
      void invoke("plugin_frame_post", {
        frameId,
        message: { type: "event", event, payload },
      }).catch(() => undefined);
    });
    const dispatch = createPluginBridgeDispatcher({
      frameId,
      onRequest: async (req) =>
        dispatchPluginHostCall(req.method, req.params, {
          installId: editor.pluginKey,
          pluginName: editor.pluginName,
          frameId,
          surface: "editor",
          userActivation: Boolean(req.userActivation),
          hasCapability: () => true,
          services: hostServices,
        }),
      onEvent: (evt) => {
        const body =
          evt.payload && typeof evt.payload === "object"
            ? (evt.payload as Record<string, unknown>)
            : {};
        handleMessage({ type: evt.event, ...body });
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
    active,
    nativeReady,
    frameId,
    editor.pluginKey,
    editor.pluginName,
    handleMessage,
    hostServices,
  ]);

  const handleBoundsChange = useCallback(
    (rect: { x: number; y: number; width: number; height: number }) => {
      if (!nativeReady) return;
      void invoke("plugin_frame_bounds", {
        frameId,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
      }).catch(() => undefined);
    },
    [frameId, nativeReady],
  );

  const handleThemeChange = useCallback(
    (theme: PluginFrameTheme) => {
      postToFrame({ type: "theme.changed", theme });
    },
    [postToFrame],
  );

  const toggleFast = useCallback(() => {
    setFastMode((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(PACE_STORAGE_KEY, next ? "fast" : "human");
      } catch {
        // ignore storage errors
      }
      return next;
    });
  }, []);

  const handleUndo = useCallback(() => {
    const res = session.undo();
    setCanUndo(session.canUndo());
    if (res.ok) {
      setErrorBanner(undefined);
      postToFrame({
        type: "editor.sync",
        content: session.getContent(),
        version: res.version,
      });
    }
  }, [session, postToFrame]);

  const presenceSlot = editor.sdkRoom ? (
    <div className="flex items-center gap-1.5">
      <Badge variant="outline">Multiplayer room</Badge>
      {activeAgents.map((agent) => (
        <Badge key={agent.id} tone="blue">
          {agent.name}
        </Badge>
      ))}
    </div>
  ) : undefined;

  return (
    <PluginCustomEditorShell
      editorTitle={editor.contribution.title}
      view={active ? "custom" : "source"}
      onViewChange={(view) => onToggleSource(view === "source")}
      errorBanner={active ? errorBanner : undefined}
      presenceSlot={presenceSlot}
      sdkRoomControls={
        editor.sdkRoom
          ? {
              paused,
              fastMode,
              canUndo,
              onTogglePause: () => setPaused((p) => !p),
              onToggleFast: toggleFast,
              onUndo: handleUndo,
            }
          : undefined
      }
    >
      {active ? (
        <>
          {editor.sdkRoom && activeAgents.length > 0 && (
            <AgentPulse kind="glow" tones={["blue"]} className="z-20" />
          )}
          <PluginSandboxFrame
            title={editor.contribution.title}
            mode={
              editor.frame === "isolated" ? "isolated" : effectiveIsolated ? "isolated" : "iframe"
            }
            requiredFrame={editor.frame}
            isolatedAvailable={effectiveIsolated}
            sandboxUrl={sandboxUrl}
            html={editor.assets[editor.contribution.entry]}
            onBoundsChange={handleBoundsChange}
            onMessage={handleMessage}
            onThemeChange={handleThemeChange}
            frameRef={frameRef}
          />
        </>
      ) : (
        source
      )}
    </PluginCustomEditorShell>
  );
}
