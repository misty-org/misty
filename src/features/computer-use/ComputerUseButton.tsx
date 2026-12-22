import { listen } from "@tauri-apps/api/event";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Lock,
  Mic,
  MousePointer2,
  MousePointerClick,
  ScanEye,
  Settings,
  Square,
  SquareMousePointer,
  Volume2,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  IconButton,
  IndicatorDot,
  Mark,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  Switch,
  Text,
  Tooltip,
  type FreefallMode,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openSettings } from "@/features/settings";
import {
  computerUseAPI,
  desktopCopilotAPI,
  whisperServerAPI,
  type ComputerUsePermissions,
  type DesktopCopilotConfigPatch,
  type DesktopCopilotSnapshot,
  type WhisperServerStatus,
} from "./computer_use_attachment";
import {
  ComputerUseOnboarding,
  type ComputerUseOnboardingStep,
} from "./ComputerUseOnboarding";
import { WhisperSetupControls } from "./WhisperSetupControls";

type Shown = Pick<
  DesktopCopilotSnapshot,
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

const idlePermissions: ComputerUsePermissions = {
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
 * Top-right Buddy (computer-use) docked popover: controls, floating cursor preview, macOS
 * permissions (with guided drag-to-Settings onboarding), local Whisper setup, and engine choice.
 */
export function ComputerUseButton() {
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<Shown>(idle);
  const [permissions, setPermissions] = useState<ComputerUsePermissions>(idlePermissions);
  const [whisper, setWhisper] = useState<WhisperServerStatus | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState<ComputerUseOnboardingStep | null>(null);
  const [permissionsExpanded, setPermissionsExpanded] = useState(false);
  const [whisperExpanded, setWhisperExpanded] = useState(false);
  const [error, setError] = useState("");

  const applyCopilot = useCallback((next: DesktopCopilotSnapshot) => {
    setState(next);
    setPermissions(next.permissions);
  }, []);

  const refreshDiagnostics = useCallback(() => {
    if (!hasTauriInternals()) return;
    void computerUseAPI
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
    void desktopCopilotAPI
      .state()
      .then((next) => {
        if (current) applyCopilot(next);
      })
      .catch(() => undefined);
    void whisperServerAPI
      .status(false)
      .then((next) => {
        if (current) setWhisper(next);
      })
      .catch(() => undefined);

    const stopState = listen<DesktopCopilotSnapshot>("misty://copilot-state", (event) =>
      applyCopilot(event.payload),
    );
    const stopOpenSetup = listen<{ step?: ComputerUseOnboardingStep | null }>(
      "misty://open-computer-use-setup",
      (event) => {
        setOpen(false);
        setOnboardingStep(event.payload?.step ?? null);
        setOnboardingOpen(true);
      },
    );

    return () => {
      current = false;
      void stopState.then((off) => off()).catch(() => undefined);
      void stopOpenSetup.then((off) => off()).catch(() => undefined);
    };
  }, [applyCopilot]);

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
      void computerUseAPI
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

  const configure = (patch: DesktopCopilotConfigPatch) => {
    setError("");
    void desktopCopilotAPI
      .setConfig(patch)
      .then(applyCopilot)
      .catch((err) =>
        setError(typeof err === "string" ? err : "Couldn't update Buddy settings."),
      );
  };

  const openWizard = (step?: ComputerUseOnboardingStep) => {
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
          <div className="shrink-0 border-b border-charcoal-border px-3.5 py-2.5">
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

          <div className="misty-scrollbar-floating flex min-h-0 flex-1 flex-col gap-3 overflow-x-hidden overflow-y-auto px-3.5 py-3">
            {/* Primary controls */}
            <div className="flex items-center gap-2">
              <Button
                variant={state.visible ? "secondary" : "primary"}
                className="min-w-0 flex-1"
                onClick={() =>
                  void desktopCopilotAPI
                    .toggle()
                    .then(applyCopilot)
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
                    void computerUseAPI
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
                    void computerUseAPI.stop().catch(() => setError("Couldn't stop Buddy."))
                  }
                >
                  Stop
                </Button>
              ) : null}
            </div>

            {/* Mode & engine */}
            <div className="grid grid-cols-2 gap-2.5">
              <div className="flex min-w-0 flex-col gap-1">
                <Text bare size="caption" weight="medium" tone="muted">
                  Mode
                </Text>
                <OptionSelect
                  aria-label="Buddy control mode"
                  value={state.mode}
                  onValueChange={(mode) => configure({ mode: mode as FreefallMode })}
                  options={[
                    { value: "background", label: "Background" },
                    { value: "dry_run", label: "Dry-run" },
                    { value: "guide", label: "Guide" },
                    {
                      value: "drive",
                      label: state.driveConsent ? "Drive" : "Drive (locked)",
                      disabled: !state.driveConsent,
                      reason: state.driveConsent
                        ? undefined
                        : "Enable Allow Drive mode below first.",
                    },
                  ]}
                />
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Text bare size="caption" weight="medium" tone="muted">
                  Engine
                </Text>
                <OptionSelect
                  aria-label="Buddy CLI engine"
                  value={state.engineId}
                  onValueChange={(engineId) => configure({ engineId })}
                  options={
                    state.availableEngines.length > 0
                      ? state.availableEngines.map((engine) => ({
                          value: engine.id,
                          icon: <Mark of={`engine:${engine.id}`} label={engine.name} aria-hidden />,
                          label: engine.installed ? engine.name : `${engine.name} (not installed)`,
                          disabled: !engine.installed,
                          reason: engine.installed
                            ? undefined
                            : `Install ${engine.name} to use it here.`,
                        }))
                      : [
                          {
                            value: state.engineId,
                            icon: <Mark of={`engine:${state.engineId}`} aria-hidden />,
                            label: state.engineId,
                          },
                        ]
                  }
                />
              </div>
            </div>

            {/* Quick toggles */}
            <div className="flex flex-col gap-2.5 rounded-lg border border-charcoal-border bg-charcoal-workspace/50 px-3 py-2.5">
              <label className="flex min-h-6 cursor-pointer items-center justify-between gap-3">
                <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                  <MousePointerClick aria-hidden className="size-4 shrink-0 text-cream-muted" />
                  Allow Drive mode
                </span>
                <Switch
                  aria-label="Allow Drive mode"
                  checked={state.driveConsent}
                  onCheckedChange={(driveConsent) => configure({ driveConsent })}
                />
              </label>
              <label className="flex min-h-6 cursor-pointer items-center justify-between gap-3">
                <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                  <Lock aria-hidden className="size-4 shrink-0 text-cream-muted" />
                  Private mode
                </span>
                <Switch
                  aria-label="Private mode"
                  checked={state.privateMode}
                  onCheckedChange={(privateMode) => configure({ privateMode })}
                />
              </label>
              <label className="flex min-h-6 cursor-pointer items-center justify-between gap-3">
                <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                  <Volume2 aria-hidden className="size-4 shrink-0 text-cream-muted" />
                  Speak replies
                </span>
                <Switch
                  aria-label="Speak replies"
                  checked={state.speakReplies}
                  onCheckedChange={(speakReplies) => configure({ speakReplies })}
                />
              </label>
            </div>

            {/* Permissions setup section */}
            {permissions.osPermissionsRequired ? (
              <div className="flex flex-col gap-2.5 rounded-lg border border-charcoal-border bg-charcoal-bg/60 p-3">
                <button
                  type="button"
                  onClick={() => setPermissionsExpanded((v) => !v)}
                  className="flex w-full cursor-pointer items-center justify-between gap-2 text-left"
                >
                  <span className="inline-flex min-w-0 items-center gap-1.5 text-meta font-semibold text-cream-bright">
                    {permissionsExpanded ? (
                      <ChevronDown aria-hidden className="size-4 shrink-0 text-cream-muted" />
                    ) : (
                      <ChevronRight aria-hidden className="size-4 shrink-0 text-cream-muted" />
                    )}
                    macOS permissions
                  </span>
                  {missingAnyPerm ? (
                    <Badge tone="amber">{missingCount} missing</Badge>
                  ) : (
                    <Badge tone="green">All allowed</Badge>
                  )}
                </button>

                {permissionsExpanded ? (
                  <div className="flex flex-col gap-2.5 pt-0.5">
                    <div className="flex min-h-7 items-center justify-between gap-3">
                      <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                        <ScanEye aria-hidden className="size-4 shrink-0 text-cream-muted" />
                        Screen Recording
                      </span>
                      {permissions.screenRecording ? (
                        <Text
                          bare
                          size="caption"
                          tone="muted"
                          className="inline-flex shrink-0 items-center gap-1"
                        >
                          <Check aria-hidden className="size-3.5 text-tone-green" />
                          Allowed
                        </Text>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => openWizard("screenRecording")}
                        >
                          Set up
                        </Button>
                      )}
                    </div>

                    <div className="flex min-h-7 items-center justify-between gap-3">
                      <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                        <MousePointerClick aria-hidden className="size-4 shrink-0 text-cream-muted" />
                        Accessibility
                      </span>
                      {permissions.accessibility ? (
                        <Text
                          bare
                          size="caption"
                          tone="muted"
                          className="inline-flex shrink-0 items-center gap-1"
                        >
                          <Check aria-hidden className="size-3.5 text-tone-green" />
                          Allowed
                        </Text>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => openWizard("accessibility")}
                        >
                          Set up
                        </Button>
                      )}
                    </div>

                    <div className="flex min-h-7 items-center justify-between gap-3">
                      <span className="inline-flex min-w-0 items-center gap-2 text-meta text-cream">
                        <Mic aria-hidden className="size-4 shrink-0 text-cream-muted" />
                        Microphone
                      </span>
                      {permissions.microphone === "granted" ? (
                        <Text
                          bare
                          size="caption"
                          tone="muted"
                          className="inline-flex shrink-0 items-center gap-1"
                        >
                          <Check aria-hidden className="size-3.5 text-tone-green" />
                          Allowed
                        </Text>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => openWizard("microphone")}
                        >
                          Allow
                        </Button>
                      )}
                    </div>

                    <div className="flex items-center justify-end gap-2 pt-1">
                      {missingScreen ? (
                        <Button
                          size="sm"
                          variant="quiet"
                          onClick={() =>
                            void computerUseAPI
                              .relaunch()
                              .catch(() => setError("Couldn't restart Misty."))
                          }
                        >
                          Restart
                        </Button>
                      ) : null}
                      <Button
                        size="sm"
                        variant={missingAnyPerm ? "primary" : "secondary"}
                        className="min-w-0 flex-1"
                        onClick={() => openWizard()}
                      >
                        {missingAnyPerm ? "Guided setup" : "Verify permissions"}
                      </Button>
                    </div>
                  </div>
                ) : null}
              </div>
            ) : null}

            {/* Whisper setup section */}
            <div className="flex flex-col gap-2.5 rounded-lg border border-charcoal-border bg-charcoal-bg/60 p-3">
              <button
                type="button"
                onClick={() => setWhisperExpanded((v) => !v)}
                className="flex w-full cursor-pointer items-center justify-between gap-2 text-left"
              >
                <span className="inline-flex min-w-0 items-center gap-1.5 text-meta font-semibold text-cream-bright">
                  {whisperExpanded ? (
                    <ChevronDown aria-hidden className="size-4 shrink-0 text-cream-muted" />
                  ) : (
                    <ChevronRight aria-hidden className="size-4 shrink-0 text-cream-muted" />
                  )}
                  Whisper voice server
                </span>
                {whisperReady ? (
                  <Badge tone="green">Ready</Badge>
                ) : whisperUnreachable ? (
                  <Badge tone="amber">Unreachable</Badge>
                ) : (
                  <Badge variant="outline">Setup</Badge>
                )}
              </button>

              {whisperExpanded ? (
                <div className="pt-0.5">
                  <WhisperSetupControls
                    compact
                    onStatusChange={setWhisper}
                    onError={setError}
                    onNavigate={() => setOpen(false)}
                  />
                </div>
              ) : null}
            </div>

            {error ? (
              <Text size="caption" tone="danger" wrap>
                {error}
              </Text>
            ) : null}
          </div>

          {/* Footer */}
          <div className="flex shrink-0 items-center justify-between gap-2 border-t border-charcoal-border px-3.5 py-2">
            <Button
              size="sm"
              variant="quiet"
              icon={Settings}
              onClick={() => {
                setOpen(false);
                openSettings("agents-computer-use");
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

      <ComputerUseOnboarding
        open={onboardingOpen}
        onOpenChange={setOnboardingOpen}
        initialStep={onboardingStep}
        permissions={permissions}
        onPermissionsChange={setPermissions}
        onOpenBuddy={() =>
          void desktopCopilotAPI
            .toggle()
            .then(applyCopilot)
            .catch(() => undefined)
        }
      />
    </>
  );
}
