import "@app/styles/styles.css";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import {
  BuddyNotchIsland,
  type BuddyCaptionState,
  type BuddyProactiveCardItem,
  type BuddyMode,
} from "@misty-ui/desktop";
import {
  buddyAPI,
  type BuddyDictationEvent,
  type BuddyNotchGeometry,
  type BuddyProactiveSnapshot,
} from "@features/agents/buddy/buddyApi";
import { buddyControls, type BuddySnapshot } from "@features/agents/buddy/buddyControlsHelpers";
import { applyCachedAppTheme } from "@features/settings";

document.documentElement.dataset.view = "buddy";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

function formatError(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

const DEFAULT_SNAPSHOT: BuddySnapshot = {
  visible: true,
  busy: false,
  listening: false,
  status: "",
  answer: "",
  error: "",
  activeTool: null,
  companionMood: "idle",
  pendingConfirmation: null,
  engineId: "codex",
  chat: { account: "", id: "", engine: "" },
  turns: [],
  availableEngines: [{ id: "codex", name: "Codex", installed: true }],
  mode: "background",
  driveConsent: false,
  privateMode: false,
  speakReplies: true,
  voiceAvailable: false,
  permissions: {
    accessibility: true,
    screenRecording: true,
    osPermissionsRequired: false,
  },
};

function BuddyApp() {
  const [snapshot, setSnapshot] = useState<BuddySnapshot>(DEFAULT_SNAPSHOT);
  const [notch, setNotch] = useState<BuddyNotchGeometry | null>(null);
  const [caption, setCaption] = useState<BuddyCaptionState | null>(null);
  const [dictating, setDictating] = useState(false);
  const [drawMode, setDrawMode] = useState(false);
  const [proactiveCards, setProactiveCards] = useState<BuddyProactiveCardItem[]>([]);
  const [shortcutLabel, setShortcutLabel] = useState("Ctrl+Option");
  const [draft, setDraft] = useState("");
  const [dismissedText, setDismissedText] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);

  const applySnapshot = useCallback((next: BuddySnapshot) => {
    setSnapshot(next);
    if (next.busy || next.listening || next.answer || next.error || next.pendingConfirmation) {
      setDismissedText("");
    }
  }, []);

  useEffect(() => {
    let active = true;
    void buddyControls
      .state()
      .then((snap) => active && applySnapshot(snap))
      .catch(() => undefined);
    void buddyAPI
      .notchGeometry()
      .then((geom) => active && setNotch(geom))
      .catch(() => undefined);
    void buddyAPI
      .hotkeysGet()
      .then(
        (cfg) =>
          active && setShortcutLabel(cfg.buddyShortcut === "ctrl+alt" ? "Ctrl+Alt" : "Ctrl+Option"),
      )
      .catch(() => undefined);
    void buddyAPI
      .proactiveSnapshot()
      .then((p) => active && setProactiveCards(p.cards))
      .catch(() => undefined);

    const uState = listen<BuddySnapshot>("misty://buddy-state", (e) => {
      if (active) applySnapshot(e.payload);
    });
    const uCaption = listen<BuddyCaptionState>("misty://buddy-caption", (e) => {
      if (active) setCaption(e.payload);
    });
    const uDict = listen<BuddyDictationEvent>("misty://buddy-dictation", (e) => {
      if (active) setDictating(e.payload.active || e.payload.transcribing);
    });
    const uPro = listen<BuddyProactiveSnapshot>("misty://buddy-proactive", (e) => {
      if (active) setProactiveCards(e.payload.cards);
    });
    const uAnn = listen<{ drawMode?: boolean }>("misty://buddy-annotations", (e) => {
      if (active && typeof e.payload.drawMode === "boolean") setDrawMode(e.payload.drawMode);
    });

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (snapshot.busy || snapshot.listening || snapshot.pendingConfirmation) {
        void buddyControls
          .escape()
          .then(applySnapshot)
          .catch(() => undefined);
      } else {
        void buddyControls.escape().catch(() => undefined);
        void buddyControls
          .hide()
          .then(applySnapshot)
          .catch(() => undefined);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
      void uState.then((stop) => stop()).catch(() => undefined);
      void uCaption.then((stop) => stop()).catch(() => undefined);
      void uDict.then((stop) => stop()).catch(() => undefined);
      void uPro.then((stop) => stop()).catch(() => undefined);
      void uAnn.then((stop) => stop()).catch(() => undefined);
    };
  }, [applySnapshot, snapshot.busy, snapshot.listening, snapshot.pendingConfirmation]);

  useLayoutEffect(() => {
    const node = containerRef.current;
    if (!node) return;
    const syncHeight = () => {
      const nextHeight = Math.ceil(node.getBoundingClientRect().height);
      if (nextHeight > 0) {
        void buddyControls.resize(nextHeight).catch(() => undefined);
      }
    };
    syncHeight();
    const observer = new ResizeObserver(syncHeight);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  const responseKey = `${snapshot.error}|${snapshot.answer}`;
  const hideResponse = dismissedText === responseKey;

  return (
    <div ref={containerRef} className="w-full">
      <BuddyNotchIsland
        hasNotch={Boolean(notch?.hasNotch)}
        safeTop={notch?.safeTop ?? 0}
        value={draft}
        onValueChange={setDraft}
        onSubmit={(prompt) => {
          setDraft("");
          setDismissedText("");
          void buddyControls.run(prompt).then(applySnapshot, (err) => {
            setSnapshot((prev) => ({ ...prev, busy: false, error: formatError(err) }));
          });
        }}
        busy={snapshot.busy}
        listening={snapshot.listening}
        dictating={dictating}
        status={snapshot.status}
        answer={hideResponse ? "" : snapshot.answer}
        error={hideResponse ? "" : snapshot.error}
        caption={caption}
        companionMood={snapshot.companionMood}
        mode={snapshot.mode}
        onModeChange={(mode: BuddyMode) => {
          void buddyControls
            .setConfig({ mode })
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        pendingConfirmation={snapshot.pendingConfirmation}
        onConfirmAction={(id) => {
          void buddyControls
            .confirm(id, true)
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        onCancelAction={(id) => {
          void buddyControls
            .confirm(id, false)
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        proactiveCards={proactiveCards}
        onConfirmProactive={(id) => {
          void buddyAPI
            .proactiveConfirm(id)
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        onDismissProactive={(id) => {
          void buddyAPI
            .proactiveDismiss(id)
            .then((p) => setProactiveCards(p.cards))
            .catch(() => undefined);
        }}
        onVoiceToggle={() => {
          setDismissedText("");
          const call = snapshot.listening ? buddyControls.voiceStop() : buddyControls.voiceStart();
          void call.then(applySnapshot, (err) => {
            setSnapshot((prev) => ({
              ...prev,
              listening: false,
              busy: false,
              error: formatError(err),
            }));
          });
        }}
        onStop={() => {
          void buddyControls
            .stop()
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        drawMode={drawMode}
        onToggleDrawMode={() => {
          void buddyAPI
            .setDrawMode(!drawMode)
            .then((next) => setDrawMode(next))
            .catch(() => undefined);
        }}
        onClearAnnotations={() => {
          void buddyControls
            .clearAnnotations()
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        onDismissResponse={() => setDismissedText(responseKey)}
        onHide={() => {
          void buddyControls
            .hide()
            .then(applySnapshot)
            .catch(() => undefined);
        }}
        shortcutLabel={shortcutLabel}
        buddyName={snapshot.name || undefined}
      />
    </div>
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<BuddyApp />);
}
