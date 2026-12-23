import { listen } from "@tauri-apps/api/event";
import { MousePointer2, Settings, Square, SquareMousePointer } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  IconButton,
  IndicatorDot,
  Popover,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  Separator,
  Text,
  Tooltip,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openSettings } from "@/features/settings";
import {
  buddyPermissionsAPI,
  buddyControls,
  whisperServerAPI,
  type BuddyPermissions,
  type BuddyConfigPatch,
  type BuddySnapshot,
  type WhisperServerStatus,
} from "./buddy_controls";
import { BuddyFold } from "./BuddyFold";
import type { BuddyOnboardingStep } from "./BuddyOnboarding";
import { BuddyPermissionsFold } from "./BuddyPermissionsFold";
import { BuddyQuickSettings } from "./BuddyQuickSettings";
import { lazyPart } from "@/shared/lib/LazyPart";

const BuddyOnboarding = lazyPart(() => import("./BuddyOnboarding").then((m) => m.BuddyOnboarding));
const WhisperSetupControls = lazyPart(() =>
  import("./WhisperSetupControls").then((m) => m.WhisperSetupControls),
);

type Shown = Pick<
  BuddySnapshot,
  | "visible"
  | "busy"
  | "listening"
  | "mode"
  | "engineId"
  | "availableEngines"
  | "driveConsent"
  | "privateMode"
  | "speakReplies"
  | "voiceAvailable"
  | "permissions"
>;

const idlePermissions: BuddyPermissions = {
  accessibility: true,
  screenRecording: true,
  microphone: "granted",
  osPermissionsRequired: false,
};

const idle: Shown = {
  visible: false,
  busy: false,
  listening: false,
  mode: "background",
  engineId: "codex",
  availableEngines: [],
  driveConsent: false,
  privateMode: false,
  speakReplies: false,
  voiceAvailable: false,
  permissions: idlePermissions,
};

function whisperIsReady(status: WhisperServerStatus | null): boolean {
  if (!status) return false;
  if (status.config.mode === "external") return status.reachable;
  return status.cliBinaryAvailable && status.installedModels.length > 0;
}

/**
 * Top-right Buddy docked popover: controls, floating cursor preview, macOS
 * permissions (with guided drag-to-Settings onboarding), local Whisper setup, and engine choice.
 */
export function BuddyButton() {
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<Shown>(idle);
  const [permissions, setPermissions] = useState<BuddyPermissions>(idlePermissions);
  const [whisper, setWhisper] = useState<WhisperServerStatus | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState<BuddyOnboardingStep | null>(null);
  const [permissionsExpanded, setPermissionsExpanded] = useState(false);
  const [whisperExpanded, setWhisperExpanded] = useState(false);
  const [error, setError] = useState("");

  const applyBuddy = useCallback((next: BuddySnapshot) => {
    setState(next);
    setPermissions(next.permissions);
  }, []);

  const refreshDiagnostics = useCallback(() => {
    if (!hasTauriInternals()) return;
    void buddyPermissionsAPI
      .permissions()
      .then(setPermissions)
      .catch(() => undefined);
    void whisperServerAPI
      .status(false)
      .then(setWhisper)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let current = true;
    void buddyControls
      .state()
      .then((next) => {
        if (current) applyBuddy(next);
      })
      .catch(() => undefined);
    void whisperServerAPI
      .status(false)
      .then((next) => {
        if (current) setWhisper(next);
      })
      .catch(() => undefined);

    const stopState = listen<BuddySnapshot>("misty://buddy-state", (event) =>
      applyBuddy(event.payload),
    );
    return () => {
      current = false;
      void stopState.then((off) => off()).catch(() => undefined);
    };
  }, [applyBuddy]);

  const missingScreen = permissions.osPermissionsRequired && !permissions.screenRecording;
  const missingAx = permissions.osPermissionsRequired && !permissions.accessibility;
  const missingMic = permissions.osPermissionsRequired && permissions.microphone !== "granted";
  const missingAnyPerm = missingScreen || missingAx || missingMic;
  const whisperReady = whisper ? whisperIsReady(whisper) : state.voiceAvailable;
  const whisperUnreachable =
    whisper?.config.mode === "external" && !whisper.reachable && Boolean(whisper.probeError);

  useEffect(() => {
    if (!open || !hasTauriInternals()) return;
    setError("");
    refreshDiagnostics();
    if (missingAnyPerm) setPermissionsExpanded(true);
    if (!whisperReady) setWhisperExpanded(true);
    const timer = window.setInterval(() => {
      void buddyPermissionsAPI
        .permissions()
        .then(setPermissions)
        .catch(() => undefined);
    }, 1500);
    window.addEventListener("focus", refreshDiagnostics);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", refreshDiagnostics);
    };
  }, [open, refreshDiagnostics]); // eslint-disable-line react-hooks/exhaustive-deps

  const configure = (patch: BuddyConfigPatch) => {
    setError("");
    void buddyControls
      .setConfig(patch)
      .then(applyBuddy)
      .catch((err) => setError(typeof err === "string" ? err : "Couldn't update Buddy settings."));
  };

  const openWizard = (step?: BuddyOnboardingStep) => {
    setOpen(false);
    setOnboardingStep(step ?? null);
    setOnboardingOpen(true);
  };

  const active = state.busy || state.listening;
  const needsAttention = missingScreen || missingAx;
  const missingCount = [missingScreen, missingAx, missingMic].filter(Boolean).length;

  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <span className="relative flex">
          <Tooltip content={needsAttention ? "Buddy (setup needed)" : "Buddy"}>
            <PopoverTrigger asChild>
              <IconButton label="Buddy" aria-pressed={state.visible || open}>
                <SquareMousePointer />
              </IconButton>
            </PopoverTrigger>
          </Tooltip>
          {active ? (
            <IndicatorDot state="working" />
          ) : needsAttention ? (
            <IndicatorDot state="waiting" />
          ) : null}
        </span>

        <PopoverContent side="bottom" align="end" kind="flush" size="xl">
          <div className="shrink-0 px-3.5 py-2.5">
            <PopoverHeader
              title={
                <span className="inline-flex items-center gap-2">
                  <span>Buddy</span>
                  {active ? (
                    <Badge tone="violet">Active</Badge>
                  ) : missingAnyPerm ? (
                    <Badge tone="amber">{missingCount} needed</Badge>
                  ) : (
                    <Badge tone="green">Ready</Badge>
                  )}
                </span>
              }
            />
          </div>
          <Separator />

          <div className="misty-scrollbar-floating flex min-h-0 flex-1 flex-col gap-3 overflow-x-hidden overflow-y-auto px-3.5 py-3">
            {/* Primary controls */}
            <div className="flex items-center gap-2">
              <Button
                variant={state.visible ? "secondary" : "primary"}
                className="flex-1"
                onClick={() =>
                  void buddyControls
                    .toggle()
                    .then(applyBuddy)
                    .catch((err) =>
                      setError(typeof err === "string" ? err : "Couldn't toggle Buddy."),
                    )
                }
              >
                {state.visible ? "Close Buddy" : "Open Buddy"}
              </Button>
              <Tooltip content="Preview floating Buddy cursor">
                <IconButton
                  label="Preview Buddy cursor"
                  onClick={() =>
                    void buddyPermissionsAPI
                      .previewCursor()
                      .catch(() => setError("Couldn't preview Buddy's cursor."))
                  }
                >
                  <MousePointer2 />
                </IconButton>
              </Tooltip>
              {active ? (
                <Button
                  variant="danger"
                  icon={Square}
                  onClick={() =>
                    void buddyPermissionsAPI.stop().catch(() => setError("Couldn't stop Buddy."))
                  }
                >
                  Stop
                </Button>
              ) : null}
            </div>

            <BuddyQuickSettings state={state} onConfigure={configure} />

            {permissions.osPermissionsRequired ? (
              <BuddyPermissionsFold
                missing={{
                  screenRecording: missingScreen,
                  accessibility: missingAx,
                  microphone: missingMic,
                }}
                open={permissionsExpanded}
                onOpenChange={setPermissionsExpanded}
                onSetUp={openWizard}
                onRestart={() =>
                  void buddyPermissionsAPI
                    .relaunch()
                    .catch(() => setError("Couldn't restart Misty."))
                }
              />
            ) : null}

            <BuddyFold
              title="Whisper voice server"
              open={whisperExpanded}
              onOpenChange={setWhisperExpanded}
              state={
                whisperReady ? (
                  <Badge tone="green">Ready</Badge>
                ) : whisperUnreachable ? (
                  <Badge tone="amber">Unreachable</Badge>
                ) : (
                  <Badge variant="outline">Setup</Badge>
                )
              }
            >
              <WhisperSetupControls
                compact
                onStatusChange={setWhisper}
                onError={setError}
                onNavigate={() => setOpen(false)}
              />
            </BuddyFold>

            {error ? (
              <Text size="caption" tone="danger" wrap>
                {error}
              </Text>
            ) : null}
          </div>

          <Separator />
          <div className="flex shrink-0 items-center justify-between gap-2 px-3.5 py-2">
            <Button
              size="sm"
              variant="quiet"
              icon={Settings}
              onClick={() => {
                setOpen(false);
                openSettings("agents-buddy");
              }}
            >
              All settings
            </Button>
            <Text bare size="caption" tone="muted">
              Esc ×2 stops all
            </Text>
          </div>
        </PopoverContent>
      </Popover>

      {(onboardingOpen || onboardingStep) && (
        <BuddyOnboarding
          open={onboardingOpen}
          onOpenChange={setOnboardingOpen}
          initialStep={onboardingStep}
          permissions={permissions}
          onPermissionsChange={setPermissions}
          onOpenBuddy={() =>
            void buddyControls
              .toggle()
              .then(applyBuddy)
              .catch(() => undefined)
          }
        />
      )}
    </>
  );
}
