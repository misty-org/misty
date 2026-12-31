import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, type ReactNode } from "react";
import { Portal, Surface, ViewHeader, ViewportLayer } from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";

function setWindowFullscreen(on: boolean) {
  if (hasTauriInternals()) {
    void getCurrentWindow()
      .setFullscreen(on)
      .catch(() => undefined);
    return;
  }
  if (typeof document === "undefined") return;
  if (on && document.documentElement.requestFullscreen && !document.fullscreenElement) {
    void document.documentElement.requestFullscreen().catch(() => undefined);
  } else if (!on && document.fullscreenElement && document.exitFullscreen) {
    void document.exitFullscreen().catch(() => undefined);
  }
}

export function CallFullscreenFrame({
  title,
  onExit,
  children,
}: {
  title: string;
  onExit(): void;
  children: ReactNode;
}) {
  useEffect(() => {
    setWindowFullscreen(true);
    return () => setWindowFullscreen(false);
  }, []);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (document.querySelector("[data-radix-popper-content-wrapper]")) return;
      onExit();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onExit]);
  return (
    <Portal>
      <ViewportLayer layer="workspace-overlay">
        <Surface tone="page" className="flex size-full flex-col">
          <ViewHeader title={title} />
          {children}
        </Surface>
      </ViewportLayer>
    </Portal>
  );
}
