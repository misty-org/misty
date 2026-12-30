import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink, Globe, Hand, Maximize2, Minimize2, Play, X } from "lucide-react";
import { Badge, IconButton, PaneLoading, Text, notify } from "@misty/ui";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useAgentBrowser } from "./agent_browser_store";
import { useAgentBrowserPip } from "./agent_browser_pip_store";
import { hostAddress } from "./host_address";

export function AgentBrowserPip() {
  const target = useAgentBrowserPip((state) => state.target);
  const pos = useAgentBrowserPip((state) => state.pos);
  const close = useAgentBrowserPip((state) => state.close);
  const setPosition = useAgentBrowserPip((state) => state.setPosition);
  const toggleWide = useAgentBrowserPip((state) => state.toggleWide);
  const liveTab = useAgentBrowser((state) => (target ? state.tabs[target.scope] : undefined));
  const [frameSrc, setFrameSrc] = useState<string | null>(null);
  const [paused, setPaused] = useState(false);
  const dragRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(
    null,
  );

  const viewId = liveTab?.viewId ?? target?.viewId ?? "";
  const url = liveTab?.url ?? target?.url ?? "";

  useEffect(() => {
    if (!target || !viewId || !hasTauriInternals()) {
      setFrameSrc(null);
      return;
    }
    let active = true;
    const capture = () => {
      void invoke<{ dataUrl?: string; pngBase64?: string } | string>("browser_webview_picture", {
        request: { id: viewId },
      })
        .then((res) => {
          if (!active || !res) return;
          if (typeof res === "string") {
            setFrameSrc(res.startsWith("data:") ? res : `data:image/png;base64,${res}`);
          } else if (res.dataUrl) {
            setFrameSrc(res.dataUrl);
          } else if (res.pngBase64) {
            setFrameSrc(`data:image/png;base64,${res.pngBase64}`);
          }
        })
        .catch(() => undefined);
    };
    capture();
    const timer = window.setInterval(capture, 1400);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [target, viewId]);

  if (!target) return null;

  const togglePause = async () => {
    if (!target.runId) return;
    const ok = paused
      ? await aiSurfaceAPI.resumeInvocation(target.runId).catch(() => false)
      : await aiSurfaceAPI.pauseInvocation(target.runId).catch(() => false);
    if (ok) setPaused(!paused);
    else notify({ tone: "error", message: "Couldn't change agent browser state." });
  };

  const focusFull = () => {
    useSidePanel.getState().open("browser");
    close();
  };

  const width = pos.wide ? 440 : 320;

  return (
    <div
      role="region"
      aria-label="Floating agent browser preview"
      style={{
        right: `${Math.max(12, pos.x)}px`,
        bottom: `${Math.max(12, pos.y)}px`,
        width: `${width}px`,
      }}
      className="fixed z-40 flex flex-col overflow-hidden rounded-[var(--radius-lg)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-pane shadow-xl"
    >
      <div
        onPointerDown={(event) => {
          if ((event.target as HTMLElement).closest("button")) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          dragRef.current = {
            startX: event.clientX,
            startY: event.clientY,
            origX: pos.x,
            origY: pos.y,
          };
        }}
        onPointerMove={(event) => {
          if (!dragRef.current) return;
          const dx = dragRef.current.startX - event.clientX;
          const dy = dragRef.current.startY - event.clientY;
          setPosition(
            Math.max(12, Math.min(window.innerWidth - width - 12, dragRef.current.origX + dx)),
            Math.max(12, Math.min(window.innerHeight - 120, dragRef.current.origY + dy)),
            false,
          );
        }}
        onPointerUp={() => {
          if (dragRef.current) {
            dragRef.current = null;
            useAgentBrowserPip.getState().persistPosition();
          }
        }}
        className="flex cursor-grab items-center justify-between gap-1.5 border-b border-[var(--workbench-divider)] bg-row-hover px-2.5 py-1.5 select-none active:cursor-grabbing"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <Globe className="shrink-0 text-tone-blue" aria-hidden="true" />
          <Text size="caption" weight="medium">
            {url ? hostAddress(url) : target.title || "Agent browser"}
          </Text>
          {paused ? <Badge tone="amber">Paused</Badge> : null}
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          {target.runId ? (
            <IconButton
              label={paused ? "Resume agent" : "Pause agent"}
              onClick={() => void togglePause()}
            >
              {paused ? <Play /> : <Hand />}
            </IconButton>
          ) : null}
          <IconButton label={pos.wide ? "Smaller view" : "Larger view"} onClick={toggleWide}>
            {pos.wide ? <Minimize2 /> : <Maximize2 />}
          </IconButton>
          <IconButton label="Open in Browser pane" onClick={focusFull}>
            <ExternalLink />
          </IconButton>
          <IconButton label="Close floating view" onClick={close}>
            <X />
          </IconButton>
        </div>
      </div>

      <div className="flex aspect-video w-full items-center justify-center bg-surface-subtle">
        {frameSrc ? (
          <img
            src={frameSrc}
            alt={target.title || "Agent browser view"}
            className="h-full w-full object-contain"
            draggable={false}
          />
        ) : url ? (
          <Text
            bare
            as="div"
            size="caption"
            tone="muted"
            className="flex flex-col items-center gap-1 p-4 text-center"
          >
            <Globe aria-hidden="true" />
            <Text wrap>{`Watching ${hostAddress(url)}`}</Text>
          </Text>
        ) : (
          <PaneLoading label="Waiting for agent page" />
        )}
      </div>
    </div>
  );
}
