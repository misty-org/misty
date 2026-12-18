import "@/styles/styles.css";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { DesktopCopilotBar, TooltipProvider, type FreefallMode } from "@misty/ui";
import {
  computerUseAPI,
  desktopCopilotAPI,
  type DesktopCopilotSnapshot,
} from "@/features/computer-use/computer_use_attachment";
import { applyCachedAppTheme } from "@/features/settings";

document.documentElement.dataset.view = "copilot";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

function formatError(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

const DEFAULT_SNAPSHOT: DesktopCopilotSnapshot = {
  visible: true,
  busy: false,
  listening: false,
  status: "",
  answer: "",
  error: "",
  activeTool: null,
  companionMood: "idle",
  lastRoute: null,
  lastLatencyMs: null,
  timings: null,
  lastClocks: null,
  recentClocks: [],
  pendingConfirmation: null,
  engineId: "codex",
  availableEngines: [
    { id: "codex", name: "Codex", installed: true },
    { id: "claude", name: "Claude Code", installed: false },
  ],
  mode: "background",
  driveConsent: false,
  privateMode: false,
  speakReplies: false,
  voiceAvailable: false,
  permissions: {
    accessibility: true,
    screenRecording: true,
    osPermissionsRequired: false,
  },
};

function CopilotApp() {
  const [snapshot, setSnapshot] = useState<DesktopCopilotSnapshot>(DEFAULT_SNAPSHOT);
  const [draft, setDraft] = useState("");
  const [dismissedText, setDismissedText] = useState<string>("");
  const containerRef = useRef<HTMLDivElement>(null);

  const applySnapshot = useCallback((next: DesktopCopilotSnapshot) => {
    setSnapshot(next);
    if (next.busy || next.listening || next.answer || next.error || next.pendingConfirmation) {
      setDismissedText("");
    }
  }, []);

  useEffect(() => {
    let active = true;
    void desktopCopilotAPI
      .state()
      .then((snap) => {
        if (active) applySnapshot(snap);
      })
      .catch(() => undefined);

    const unlisten = listen<DesktopCopilotSnapshot>("misty://copilot-state", (event) => {
      if (active) applySnapshot(event.payload);
    });

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (snapshot.busy || snapshot.listening || snapshot.pendingConfirmation) {
        void desktopCopilotAPI
          .escape()
          .then(applySnapshot)
          .catch(() => undefined);
      } else {
        void desktopCopilotAPI.escape().catch(() => undefined);
        void desktopCopilotAPI
          .hide()
          .then(applySnapshot)
          .catch(() => undefined);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
      void unlisten.then((stop) => stop()).catch(() => undefined);
    };
  }, [applySnapshot, snapshot.busy, snapshot.listening, snapshot.pendingConfirmation]);

  useLayoutEffect(() => {
    const node = containerRef.current;
    if (!node) return;
    const syncHeight = () => {
      const nextHeight = Math.ceil(node.getBoundingClientRect().height);
      if (nextHeight > 0) {
        void desktopCopilotAPI.resize(nextHeight).catch(() => undefined);
      }
    };
    syncHeight();
    const observer = new ResizeObserver(syncHeight);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  const handleSubmit = (prompt: string) => {
    setDraft("");
    setDismissedText("");
    void desktopCopilotAPI.run(prompt).then(applySnapshot, (err) => {
      setSnapshot((prev) => ({ ...prev, busy: false, error: formatError(err) }));
    });
  };

  const handleVoiceToggle = () => {
    setDismissedText("");
    const call = snapshot.listening
      ? desktopCopilotAPI.voiceStop()
      : desktopCopilotAPI.voiceStart();
    void call.then(applySnapshot, (err) => {
      setSnapshot((prev) => ({
        ...prev,
        listening: false,
        busy: false,
        error: formatError(err),
      }));
    });
  };

  const handleConfirm = (id: string, approve: boolean) => {
    void desktopCopilotAPI.confirm(id, approve).then(applySnapshot, (err) => {
      setSnapshot((prev) => ({
        ...prev,
        pendingConfirmation: null,
        error: formatError(err),
      }));
    });
  };

  const handleStop = () => {
    void desktopCopilotAPI.stop().then(applySnapshot, (err) => {
      setSnapshot((prev) => ({ ...prev, error: formatError(err) }));
    });
  };

  const handleClearAnnotations = () => {
    void desktopCopilotAPI
      .clearAnnotations()
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handleEngineChange = (engineId: string) => {
    void desktopCopilotAPI
      .setConfig({ engineId })
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handleModeChange = (mode: FreefallMode) => {
    void desktopCopilotAPI
      .setConfig({ mode })
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handlePrivateModeChange = (privateMode: boolean) => {
    void desktopCopilotAPI
      .setConfig({ privateMode })
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handleSpeakRepliesChange = (speakReplies: boolean) => {
    void desktopCopilotAPI
      .setConfig({ speakReplies })
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handleHide = () => {
    void desktopCopilotAPI
      .hide()
      .then(applySnapshot)
      .catch(() => undefined);
  };

  const handleOpenPermissionSettings = (kind: "screenRecording" | "accessibility") => {
    void computerUseAPI.openSettings(kind).catch((err) => {
      setSnapshot((prev) => ({ ...prev, error: formatError(err) }));
    });
  };

  const handleDragMouseDown = (event: React.MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    void getCurrentWindow()
      .startDragging()
      .catch(() => undefined);
  };

  const responseKey = `${snapshot.status}|${snapshot.answer}|${snapshot.error}`;
  const dismissed = dismissedText === responseKey;
  const missingScreenRecording =
    snapshot.permissions.osPermissionsRequired && !snapshot.permissions.screenRecording;
  const missingAccessibility =
    snapshot.permissions.osPermissionsRequired && !snapshot.permissions.accessibility;

  return (
    <TooltipProvider>
      <div ref={containerRef} className="w-full">
        <DesktopCopilotBar
          value={draft}
          onValueChange={setDraft}
          onSubmit={handleSubmit}
          busy={snapshot.busy}
          listening={snapshot.listening}
          status={dismissed ? "" : snapshot.status}
          answer={dismissed ? "" : snapshot.answer}
          error={dismissed ? "" : snapshot.error}
          companionMood={snapshot.companionMood}
          lastRoute={snapshot.lastRoute}
          lastLatencyMs={snapshot.lastLatencyMs}
          timings={snapshot.timings}
          lastClocks={snapshot.lastClocks}
          pendingConfirmation={snapshot.pendingConfirmation}
          onConfirmAction={(id) => handleConfirm(id, true)}
          onCancelAction={(id) => handleConfirm(id, false)}
          engineId={snapshot.engineId}
          engines={snapshot.availableEngines}
          mode={snapshot.mode}
          driveConsent={snapshot.driveConsent}
          privateMode={snapshot.privateMode}
          speakReplies={snapshot.speakReplies}
          onEngineChange={handleEngineChange}
          onModeChange={handleModeChange}
          onPrivateModeChange={handlePrivateModeChange}
          onSpeakRepliesChange={handleSpeakRepliesChange}
          voiceAvailable={snapshot.voiceAvailable}
          onVoiceToggle={handleVoiceToggle}
          onStop={handleStop}
          onClearAnnotations={handleClearAnnotations}
          onDismissResponse={() => setDismissedText(responseKey)}
          onHide={handleHide}
          onDragHandleMouseDown={handleDragMouseDown}
          missingScreenRecording={missingScreenRecording}
          missingAccessibility={missingAccessibility}
          onOpenPermissionSettings={handleOpenPermissionSettings}
        />
      </div>
    </TooltipProvider>
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<CopilotApp />);
}
