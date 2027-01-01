import "@app/styles/styles.css";
import "katex/dist/katex.min.css";
import { listen } from "@tauri-apps/api/event";
import katex from "katex";
import { useCallback, useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import {
  ScreenAnnotationLayer,
  type ScreenAnnotationGlow,
  type ScreenAnnotationItem,
  type UserStroke,
} from "@misty-ui/desktop";
import { buddyAPI } from "@features/agents/buddy/buddyApi";
import { buddyControls, type BuddySnapshot } from "@features/agents/buddy/buddyControlsHelpers";
import { applyCachedAppTheme } from "@features/settings";

document.documentElement.dataset.view = "annotations";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

interface ExtendedAnnotationsSnapshot {
  items: ScreenAnnotationItem[];
  glow?: ScreenAnnotationGlow;
  drawMode?: boolean;
  userStrokes?: UserStroke[];
}

function AnnotationsApp() {
  const [items, setItems] = useState<ScreenAnnotationItem[]>([]);
  const [glow, setGlow] = useState<ScreenAnnotationGlow>({ active: false, waiting: false });
  const [drawMode, setDrawMode] = useState(false);
  const [userStrokes, setUserStrokes] = useState<UserStroke[]>([]);
  const [buddyName, setBuddyName] = useState<string | undefined>();

  const renderMath = useCallback((latex: string) => {
    try {
      return katex.renderToString(latex, {
        displayMode: true,
        throwOnError: false,
        trust: false,
        strict: "ignore",
      });
    } catch {
      return latex;
    }
  }, []);

  useEffect(() => {
    let active = true;
    void buddyControls
      .annotationsSnapshot()
      .then((snap) => {
        if (!active) return;
        const ext = snap as unknown as ExtendedAnnotationsSnapshot;
        setItems(ext.items ?? []);
        if (ext.glow) setGlow(ext.glow);
        if (typeof ext.drawMode === "boolean") setDrawMode(ext.drawMode);
        if (Array.isArray(ext.userStrokes)) setUserStrokes(ext.userStrokes);
      })
      .catch(() => undefined);

    void buddyControls
      .state()
      .then((snap) => {
        if (active) setBuddyName(snap.name || undefined);
      })
      .catch(() => undefined);

    const unlistenState = listen<BuddySnapshot>("misty://buddy-state", (event) => {
      if (active) setBuddyName(event.payload.name || undefined);
    });

    const unlisten = listen<ExtendedAnnotationsSnapshot>("misty://buddy-annotations", (event) => {
      if (!active) return;
      setItems(event.payload.items ?? []);
      if (event.payload.glow) setGlow(event.payload.glow);
      if (typeof event.payload.drawMode === "boolean") setDrawMode(event.payload.drawMode);
      if (Array.isArray(event.payload.userStrokes)) setUserStrokes(event.payload.userStrokes);
    });

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && drawMode) {
        event.preventDefault();
        void buddyAPI.setDrawMode(false).catch(() => undefined);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
      void unlisten.then((stop) => stop()).catch(() => undefined);
      void unlistenState.then((stop) => stop()).catch(() => undefined);
    };
  }, [drawMode]);

  return (
    <ScreenAnnotationLayer
      items={items}
      glow={glow}
      renderMath={renderMath}
      drawMode={drawMode}
      userStrokes={userStrokes}
      onStrokeComplete={(stroke) => setUserStrokes((prev) => [...prev, stroke])}
      onUndoStroke={() => setUserStrokes((prev) => prev.slice(0, -1))}
      onClearStrokes={() => setUserStrokes([])}
      onSubmitDrawing={(prompt) => {
        void buddyAPI.submitDrawing(userStrokes, prompt).catch(() => undefined);
      }}
      onExitDrawMode={() => {
        void buddyAPI.setDrawMode(false).catch(() => undefined);
      }}
      buddyName={buddyName}
    />
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<AnnotationsApp />);
}
