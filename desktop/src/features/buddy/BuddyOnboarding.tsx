import { Check, MousePointer2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Text,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  buddyPermissionsAPI,
  buddyControls,
  type BuddyPermissionKind,
  type BuddyPermissions,
  type ScreenRecordingCheck,
  type WhisperServerStatus,
} from "./buddy_controls";
import type { BuddyAppDragActions, BuddyAppIdentity } from "./BuddyAppDrag";
import {
  AccessibilityStep,
  MicrophoneStep,
  ScreenRecordingStep,
  WhisperStep,
} from "./BuddyOnboardingSteps";

export type BuddyOnboardingStep = BuddyPermissionKind | "whisper";

const STEPS: { id: BuddyOnboardingStep; label: string }[] = [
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
  permissions: BuddyPermissions | null,
  kind: BuddyPermissionKind,
): boolean {
  if (!permissions) return false;
  if (!permissions.osPermissionsRequired) return true;
  if (kind === "screenRecording") return permissions.screenRecording;
  if (kind === "accessibility") return permissions.accessibility;
  return permissions.microphone === "granted";
}

function firstMissingStep(permissions: BuddyPermissions | null): BuddyOnboardingStep {
  if (!permissions || !permissions.osPermissionsRequired) return "whisper";
  if (!permissions.screenRecording) return "screenRecording";
  if (!permissions.accessibility) return "accessibility";
  if (permissions.microphone !== "granted") return "microphone";
  return "whisper";
}

export interface BuddyOnboardingProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialStep?: BuddyOnboardingStep | null;
  permissions: BuddyPermissions | null;
  onPermissionsChange: (next: BuddyPermissions) => void;
  onOpenBuddy?: () => void;
}

export function BuddyOnboarding({
  open,
  onOpenChange,
  initialStep,
  permissions,
  onPermissionsChange,
  onOpenBuddy,
}: BuddyOnboardingProps) {
  const [step, setStep] = useState<BuddyOnboardingStep>(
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
    void buddyPermissionsAPI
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
  const app: BuddyAppIdentity = {
    appName,
    appPath: permissions?.appPath || "",
    isAppBundle: permissions?.isAppBundle ?? true,
  };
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

  const handleOpenSettings = (kind: BuddyPermissionKind) =>
    void runAction(async () => {
      await buddyPermissionsAPI.openSettings(kind);
    }, "Couldn't open macOS System Settings.");

  const handleRevealApp = () =>
    void runAction(async () => {
      await buddyPermissionsAPI.revealApp();
      setMessage(`Revealed ${appName} in Finder — you can also drag it from there.`);
    }, "Couldn't reveal Misty in Finder.");

  const handleStartDrag = () => {
    setError("");
    void buddyPermissionsAPI.startAppDrag().catch((err) => {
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
      const result = await buddyPermissionsAPI.verifyScreenRecording();
      setCheckResult(result);
      refresh();
    }, "Couldn't verify Screen Recording.");

  const handleResetPermission = (kind: "screenRecording" | "accessibility") =>
    void runAction(async () => {
      await buddyPermissionsAPI.resetPermission(kind);
      setCheckResult(null);
      setMessage(
        `Cleared the stale ${kind === "screenRecording" ? "Screen Recording" : "Accessibility"} entry for ${appName}. Drag ${appName} into System Settings now.`,
      );
      refresh();
    }, "Couldn't reset the stale permission entry.");

  const handleRelaunch = () =>
    void runAction(async () => {
      await buddyPermissionsAPI.relaunch();
    }, "Couldn't restart Misty.");

  const handleAllowMic = () =>
    void runAction(async () => {
      const next = await buddyPermissionsAPI.requestMicrophone();
      onPermissionsChange(next);
      if (next.microphone !== "granted") {
        setMessage(
          "Enable Microphone for Misty in System Settings → Privacy & Security → Microphone.",
        );
      }
    }, "Couldn't request microphone access.");

  const handlePreviewCursor = () =>
    void runAction(async () => {
      await buddyPermissionsAPI.previewCursor();
      setMessage("Gliding Buddy's floating cursor across your screen…");
    }, "Couldn't preview Buddy's cursor.");

  const handleFinish = () => {
    onOpenChange(false);
    if (onOpenBuddy) {
      onOpenBuddy();
    } else {
      void buddyControls.toggle().catch(() => undefined);
    }
  };

  const stepIndex = STEPS.findIndex((s) => s.id === step);
  const nextStep = STEPS[stepIndex + 1]?.id;
  const prevStep = STEPS[stepIndex - 1]?.id;

  const isDone = (id: BuddyOnboardingStep) => {
    if (id === "screenRecording") return screenGranted;
    if (id === "accessibility") return axGranted;
    if (id === "microphone") return micGranted;
    return whisperReady;
  };

  const dragActions = (kind: "screenRecording" | "accessibility"): BuddyAppDragActions => ({
    onOpenSettings: () => handleOpenSettings(kind),
    onRevealApp: handleRevealApp,
    onStartDrag: handleStartDrag,
    onReset: () => handleResetPermission(kind),
  });

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Buddy setup</DialogTitle>
          <DialogDescription>
            Grant macOS permissions by dragging {appName} directly into System Settings, then verify
            everything works.
          </DialogDescription>
          <div className="mt-2 flex items-center gap-1.5">
            {STEPS.map((item, idx) => {
              const active = item.id === step;
              const done = isDone(item.id);
              return (
                <Button
                  key={item.id}
                  size="sm"
                  variant={active ? "secondary" : "quiet"}
                  aria-current={active ? "step" : undefined}
                  icon={
                    done ? (
                      <Check aria-hidden className="text-tone-green" />
                    ) : (
                      <Text bare className="tabular-nums">
                        {idx + 1}
                      </Text>
                    )
                  }
                  onClick={() => {
                    setStep(item.id);
                    setError("");
                    setMessage("");
                  }}
                >
                  {item.label}
                </Button>
              );
            })}
          </div>
        </DialogHeader>

        <DialogBody className="flex flex-col gap-3">
          {step === "screenRecording" ? (
            <ScreenRecordingStep
              app={app}
              granted={screenGranted}
              busy={busy}
              checkResult={checkResult}
              drag={dragActions("screenRecording")}
              onVerify={handleVerifyScreen}
              onRelaunch={handleRelaunch}
            />
          ) : null}

          {step === "accessibility" ? (
            <AccessibilityStep
              app={app}
              granted={axGranted}
              busy={busy}
              drag={dragActions("accessibility")}
            />
          ) : null}

          {step === "microphone" ? (
            <MicrophoneStep
              granted={micGranted}
              micState={micState}
              busy={busy}
              onAllow={handleAllowMic}
              onOpenSettings={() => handleOpenSettings("microphone")}
            />
          ) : null}

          {step === "whisper" ? (
            <WhisperStep
              ready={whisperReady}
              grants={[
                { label: "Screen Recording", ok: screenGranted },
                { label: "Accessibility", ok: axGranted },
                { label: "Microphone", ok: micGranted },
              ]}
              onStatusChange={setWhisperStatus}
              onError={setError}
              onNavigate={() => onOpenChange(false)}
            />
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
