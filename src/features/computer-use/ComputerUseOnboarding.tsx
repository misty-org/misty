import {
  AlertTriangle,
  Check,
  ExternalLink,
  FolderOpen,
  Mic,
  MousePointer2,
  MousePointerClick,
  RefreshCw,
  RotateCcw,
  ScanEye,
  Sparkles,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DraggableAppTile,
  Text,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  computerUseAPI,
  desktopCopilotAPI,
  type ComputerUsePermissionKind,
  type ComputerUsePermissions,
  type ScreenRecordingCheck,
  type WhisperServerStatus,
} from "./computer_use_attachment";
import { WhisperSetupControls } from "./WhisperSetupControls";

export type ComputerUseOnboardingStep = ComputerUsePermissionKind | "whisper";

const STEPS: { id: ComputerUseOnboardingStep; label: string }[] = [
  { id: "screenRecording", label: "Screen" },
  { id: "accessibility", label: "Accessibility" },
  { id: "microphone", label: "Mic" },
  { id: "whisper", label: "Whisper" },
];

function formatError(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message.trim()) return err.message;
  return fallback;
}

export function isPermissionGranted(
  permissions: ComputerUsePermissions | null,
  kind: ComputerUsePermissionKind,
): boolean {
  if (!permissions) return false;
  if (!permissions.osPermissionsRequired) return true;
  if (kind === "screenRecording") return permissions.screenRecording;
  if (kind === "accessibility") return permissions.accessibility;
  return permissions.microphone === "granted";
}

function firstMissingStep(permissions: ComputerUsePermissions | null): ComputerUseOnboardingStep {
  if (!permissions || !permissions.osPermissionsRequired) return "whisper";
  if (!permissions.screenRecording) return "screenRecording";
  if (!permissions.accessibility) return "accessibility";
  if (permissions.microphone !== "granted") return "microphone";
  return "whisper";
}

export interface ComputerUseOnboardingProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialStep?: ComputerUseOnboardingStep | null;
  permissions: ComputerUsePermissions | null;
  onPermissionsChange: (next: ComputerUsePermissions) => void;
  onOpenBuddy?: () => void;
}

export function ComputerUseOnboarding({
  open,
  onOpenChange,
  initialStep,
  permissions,
  onPermissionsChange,
  onOpenBuddy,
}: ComputerUseOnboardingProps) {
  const [step, setStep] = useState<ComputerUseOnboardingStep>(
    initialStep ?? firstMissingStep(permissions),
  );
  const [checkResult, setCheckResult] = useState<ScreenRecordingCheck | null>(null);
  const [whisperStatus, setWhisperStatus] = useState<WhisperServerStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setStep(initialStep ?? firstMissingStep(permissions));
    setCheckResult(null);
    setMessage("");
    setError("");
  }, [open, initialStep]); // eslint-disable-line react-hooks/exhaustive-deps

  const refresh = useCallback(() => {
    if (!hasTauriInternals()) return;
    void computerUseAPI
      .permissions()
      .then(onPermissionsChange)
      .catch(() => undefined);
  }, [onPermissionsChange]);

  useEffect(() => {
    if (!open || !hasTauriInternals()) return;
    refresh();
    const timer = window.setInterval(refresh, 1000);
    window.addEventListener("focus", refresh);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", refresh);
    };
  }, [open, refresh]);

  const appName = permissions?.appName || "Misty";
  const appPath = permissions?.appPath || "";
  const isAppBundle = permissions?.isAppBundle ?? true;
  const screenGranted = isPermissionGranted(permissions, "screenRecording");
  const axGranted = isPermissionGranted(permissions, "accessibility");
  const micGranted = isPermissionGranted(permissions, "microphone");
  const micState = permissions?.microphone ?? "unknown";
  const whisperReady = Boolean(
    whisperStatus &&
      (whisperStatus.config.mode === "external"
        ? whisperStatus.reachable
        : whisperStatus.cliBinaryAvailable && whisperStatus.installedModels.length > 0),
  );

  const runAction = async (work: () => Promise<void>, fallbackError: string) => {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      await work();
    } catch (err) {
      setError(formatError(err, fallbackError));
    } finally {
      setBusy(false);
    }
  };

  const handleOpenSettings = (kind: ComputerUsePermissionKind) =>
    void runAction(async () => {
      await computerUseAPI.openSettings(kind);
    }, "Couldn't open macOS System Settings.");

  const handleRevealApp = () =>
    void runAction(async () => {
      await computerUseAPI.revealApp();
      setMessage(`Revealed ${appName} in Finder — you can also drag it from there.`);
    }, "Couldn't reveal Misty in Finder.");

  const handleStartDrag = () => {
    setError("");
    void computerUseAPI.startAppDrag().catch((err) => {
      setError(
        formatError(
          err,
          `Couldn't start drag automatically — click Reveal in Finder and drag ${appName} into System Settings.`,
        ),
      );
    });
  };

  const handleVerifyScreen = () =>
    void runAction(async () => {
      const result = await computerUseAPI.verifyScreenRecording();
      setCheckResult(result);
      refresh();
    }, "Couldn't verify Screen Recording.");

  const handleResetPermission = (kind: "screenRecording" | "accessibility") =>
    void runAction(async () => {
      await computerUseAPI.resetPermission(kind);
      setCheckResult(null);
      setMessage(
        `Cleared the stale ${kind === "screenRecording" ? "Screen Recording" : "Accessibility"} entry for ${appName}. Drag ${appName} into System Settings now.`,
      );
      refresh();
    }, "Couldn't reset the stale permission entry.");

  const handleRelaunch = () =>
    void runAction(async () => {
      await computerUseAPI.relaunch();
    }, "Couldn't restart Misty.");

  const handleAllowMic = () =>
    void runAction(async () => {
      const next = await computerUseAPI.requestMicrophone();
      onPermissionsChange(next);
      if (next.microphone !== "granted") {
        setMessage("Enable Microphone for Misty in System Settings → Privacy & Security → Microphone.");
      }
    }, "Couldn't request microphone access.");

  const handlePreviewCursor = () =>
    void runAction(async () => {
      await computerUseAPI.previewCursor();
      setMessage("Gliding Buddy's floating cursor across your screen…");
    }, "Couldn't preview Buddy's cursor.");

  const handleFinish = () => {
    onOpenChange(false);
    if (onOpenBuddy) {
      onOpenBuddy();
    } else {
      void desktopCopilotAPI.toggle().catch(() => undefined);
    }
  };

  const stepIndex = STEPS.findIndex((s) => s.id === step);
  const nextStep = STEPS[stepIndex + 1]?.id;
  const prevStep = STEPS[stepIndex - 1]?.id;

  const isDone = (id: ComputerUseOnboardingStep) => {
    if (id === "screenRecording") return screenGranted;
    if (id === "accessibility") return axGranted;
    if (id === "microphone") return micGranted;
    return whisperReady;
  };

  const renderAppDragSection = (paneLabel: string, kind: "screenRecording" | "accessibility") => (
    <div className="flex flex-col gap-2.5">
      {!isAppBundle ? (
        <div className="flex items-start gap-2 rounded-lg border border-tone-amber/30 bg-tone-amber/10 px-3 py-2">
          <AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0 text-tone-amber" />
          <Text bare size="caption" tone="default" wrap>
            Running as an unbundled dev binary (<code>{appName}</code>). macOS tracks permissions
            per exact binary — dragging this binary in works for this session, or run a packaged{" "}
            <code>.app</code> bundle for stable grants across rebuilds.
          </Text>
        </div>
      ) : null}

      <div className="flex flex-col gap-2 rounded-xl border border-charcoal-border bg-charcoal-bg/70 p-3">
        <div className="flex items-center justify-between gap-2">
          <Text bare size="caption" weight="semibold" className="text-cream-bright">
            1. Open {paneLabel}
          </Text>
          <Button
            size="sm"
            variant="secondary"
            icon={ExternalLink}
            disabled={busy}
            onClick={() => handleOpenSettings(kind)}
          >
            Open Settings
          </Button>
        </div>

        <Text bare size="caption" weight="semibold" className="mt-1 text-cream-bright">
          2. Drag {appName} directly into the System Settings list
        </Text>
        <DraggableAppTile
          appName={appName}
          appPath={appPath}
          isAppBundle={isAppBundle}
          hint={`Press and drag into ${paneLabel}`}
          onDragStartNative={handleStartDrag}
        />
        <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
          <Button
            size="sm"
            variant="quiet"
            icon={FolderOpen}
            disabled={busy}
            onClick={handleRevealApp}
          >
            Reveal in Finder
          </Button>
          <Button
            size="sm"
            variant="quiet"
            icon={RotateCcw}
            disabled={busy || !isAppBundle}
            onClick={() => handleResetPermission(kind)}
          >
            Reset stale entry
          </Button>
        </div>
      </div>
    </div>
  );

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Buddy setup</DialogTitle>
          <DialogDescription>
            Grant macOS permissions by dragging {appName} directly into System Settings, then verify
            everything works.
          </DialogDescription>
          <div className="mt-2 flex flex-wrap items-center gap-1.5">
            {STEPS.map((item, idx) => {
              const active = item.id === step;
              const done = isDone(item.id);
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => {
                    setStep(item.id);
                    setError("");
                    setMessage("");
                  }}
                  className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-caption transition-colors ${
                    active
                      ? "border-tone-blue/60 bg-tone-blue/15 text-cream-bright"
                      : done
                        ? "border-tone-green/35 bg-tone-green/10 text-tone-green"
                        : "border-charcoal-border bg-charcoal-workspace/60 text-cream-muted hover:text-cream-bright"
                  }`}
                >
                  {done ? (
                    <Check aria-hidden className="size-3" />
                  ) : (
                    <span className="tabular-nums opacity-75">{idx + 1}</span>
                  )}
                  <span>{item.label}</span>
                </button>
              );
            })}
          </div>
        </DialogHeader>

        <DialogBody className="flex flex-col gap-3">
          {step === "screenRecording" ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <ScanEye aria-hidden className="size-4 text-cream-muted" />
                  <Text bare size="control" weight="semibold" className="text-cream-bright">
                    Screen &amp; System Audio Recording
                  </Text>
                </div>
                {screenGranted ? (
                  <Badge tone="green">Allowed</Badge>
                ) : (
                  <Badge tone="amber">Not granted</Badge>
                )}
              </div>
              <Text bare size="meta" tone="muted" wrap>
                Lets Buddy see what is on your screen (unless you turn on Private mode).
              </Text>

              {renderAppDragSection("Screen & System Audio Recording", "screenRecording")}

              <div className="flex flex-col gap-2 rounded-xl border border-tone-amber/25 bg-tone-amber/5 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <Text bare size="caption" weight="semibold" className="text-cream-bright">
                    Already see {appName} toggled ON?
                  </Text>
                  <div className="flex items-center gap-1.5">
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={RefreshCw}
                      disabled={busy}
                      onClick={handleVerifyScreen}
                    >
                      Verify capture
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={busy}
                      onClick={handleRelaunch}
                    >
                      Restart Misty
                    </Button>
                  </div>
                </div>
                <Text bare size="caption" tone="muted" wrap>
                  macOS caches Screen Recording until the app restarts — and rebuilt dev apps can
                  leave a stale toggle ON. Click <strong>Restart Misty</strong> first; if it still
                  says Not granted, click <strong>Reset stale entry</strong> above and drag{" "}
                  <strong>{appName}</strong> back in.
                </Text>
              </div>

              {checkResult ? (
                <div
                  className={`flex items-start gap-2 rounded-lg border px-3 py-2 ${
                    checkResult.captureOk
                      ? "border-tone-green/35 bg-tone-green/10"
                      : "border-tone-amber/35 bg-tone-amber/10"
                  }`}
                >
                  {checkResult.captureOk ? (
                    <Check aria-hidden className="mt-0.5 size-4 shrink-0 text-tone-green" />
                  ) : (
                    <AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0 text-tone-amber" />
                  )}
                  <div className="flex flex-col gap-0.5">
                    {checkResult.error ? (
                      <Text bare size="caption" weight="semibold" className="text-cream-bright">
                        {checkResult.error}
                      </Text>
                    ) : null}
                    <Text bare size="caption" tone="muted" wrap>
                      {checkResult.hint}
                    </Text>
                  </div>
                </div>
              ) : null}
            </>
          ) : null}

          {step === "accessibility" ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <MousePointerClick aria-hidden className="size-4 text-cream-muted" />
                  <Text bare size="control" weight="semibold" className="text-cream-bright">
                    Accessibility
                  </Text>
                </div>
                {axGranted ? (
                  <Badge tone="green">Allowed</Badge>
                ) : (
                  <Badge tone="amber">Not granted</Badge>
                )}
              </div>
              <Text bare size="meta" tone="muted" wrap>
                Lets Buddy inspect buttons and text fields in Background mode and perform actions in
                Drive mode. This updates live as soon as macOS enables it.
              </Text>
              {renderAppDragSection("Accessibility", "accessibility")}
            </>
          ) : null}

          {step === "microphone" ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Mic aria-hidden className="size-4 text-cream-muted" />
                  <Text bare size="control" weight="semibold" className="text-cream-bright">
                    Microphone
                  </Text>
                </div>
                {micGranted ? (
                  <Badge tone="green">Allowed</Badge>
                ) : micState === "denied" ? (
                  <Badge tone="red">Denied</Badge>
                ) : (
                  <Badge tone="amber">Not allowed yet</Badge>
                )}
              </div>
              <Text bare size="meta" tone="muted" wrap>
                Needed only for voice commands in Buddy. Audio is transcribed locally by your
                Whisper server or whisper-cli.
              </Text>
              <div className="flex flex-wrap items-center gap-2 rounded-xl border border-charcoal-border bg-charcoal-bg/70 p-3">
                <Button
                  variant={micGranted ? "secondary" : "primary"}
                  disabled={busy || micGranted}
                  onClick={handleAllowMic}
                >
                  {micGranted ? "Microphone allowed" : "Allow Microphone"}
                </Button>
                <Button
                  variant="quiet"
                  icon={ExternalLink}
                  disabled={busy}
                  onClick={() => handleOpenSettings("microphone")}
                >
                  Open Microphone Settings
                </Button>
              </div>
            </>
          ) : null}

          {step === "whisper" ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Sparkles aria-hidden className="size-4 text-cream-muted" />
                  <Text bare size="control" weight="semibold" className="text-cream-bright">
                    Local Whisper &amp; Readiness
                  </Text>
                </div>
                {whisperReady ? (
                  <Badge tone="green">Ready</Badge>
                ) : (
                  <Badge variant="outline">Optional</Badge>
                )}
              </div>
              <div className="grid grid-cols-3 gap-2">
                {[
                  { label: "Screen Recording", ok: screenGranted },
                  { label: "Accessibility", ok: axGranted },
                  { label: "Microphone", ok: micGranted },
                ].map((row) => (
                  <div
                    key={row.label}
                    className="flex items-center justify-between gap-1.5 rounded-lg border border-charcoal-border bg-charcoal-workspace/60 px-2.5 py-2"
                  >
                    <Text bare size="caption" className="truncate text-cream-bright">
                      {row.label}
                    </Text>
                    {row.ok ? (
                      <Check aria-hidden className="size-3.5 shrink-0 text-tone-green" />
                    ) : (
                      <AlertTriangle aria-hidden className="size-3.5 shrink-0 text-tone-amber" />
                    )}
                  </div>
                ))}
              </div>
              <div className="rounded-xl border border-charcoal-border bg-charcoal-bg/70 p-3">
                <WhisperSetupControls
                  onStatusChange={setWhisperStatus}
                  onError={setError}
                  onNavigate={() => onOpenChange(false)}
                />
              </div>
            </>
          ) : null}

          {message ? (
            <Text bare size="caption" tone="muted" wrap>
              {message}
            </Text>
          ) : null}
          {error ? (
            <Text bare size="caption" tone="danger" wrap>
              {error}
            </Text>
          ) : null}
        </DialogBody>

        <DialogFooter>
          <div className="flex w-full items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              {prevStep ? (
                <Button variant="quiet" onClick={() => setStep(prevStep)}>
                  Back
                </Button>
              ) : null}
              <Button
                variant="quiet"
                icon={MousePointer2}
                disabled={busy}
                onClick={handlePreviewCursor}
              >
                Preview cursor
              </Button>
            </div>
            <div className="flex items-center gap-2">
              {nextStep ? (
                <Button variant="primary" onClick={() => setStep(nextStep)}>
                  Continue
                </Button>
              ) : (
                <Button variant="primary" onClick={handleFinish}>
                  Open Buddy
                </Button>
              )}
            </div>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
