import { MousePointer2, Pencil, Settings, SlidersHorizontal, Square } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  IconButton,
  IndicatorDot,
  OverflowFadeText,
  Popover,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  RenameItemDialog,
  RowTools,
  Separator,
  Text,
  Tooltip,
} from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openSettings } from "@/features/settings";
import {
  buddyPermissionsAPI,
  buddyControls,
  whisperServerAPI,
  type BuddyConfigPatch,
  type WhisperServerStatus,
} from "./buddyControlsHelpers";
import { buddyActivity, renameBuddy, useBuddyName, useBuddyState } from "./buddyState";
import { BuddyFold } from "./BuddyFold";
import type { BuddyOnboardingStep } from "./BuddyOnboarding";
import { BuddyPermissionsFold } from "./BuddyPermissionsFold";
import { BuddyQuickSettings } from "./BuddyQuickSettings";
import { lazyPart } from "@/shared/lib/LazyPart";

const BuddyOnboarding = lazyPart(() => import("./BuddyOnboarding").then((m) => m.BuddyOnboarding));
const WhisperSetupControls = lazyPart(() =>
  import("./WhisperSetupControls").then((m) => m.WhisperSetupControls),
);

function whisperIsReady(status: WhisperServerStatus | null): boolean {
  if (!status) return false;
  if (status.config.mode === "external") return status.reachable;
  return status.cliBinaryAvailable && status.installedModels.length > 0;
}

/**
 * Buddy's controls, from the header of its panel: showing it on screen, floating cursor preview, macOS
 * permissions (with guided drag-to-Settings onboarding), local Whisper setup, and engine choice.
 */
export function BuddyControls() {
  const [open, setOpen] = useState(false);
  const { state, permissions, setPermissions, applyBuddy } = useBuddyState();
  const buddyName = useBuddyName();
  const [renaming, setRenaming] = useState(false);
  const [whisper, setWhisper] = useState<WhisperServerStatus | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState<BuddyOnboardingStep | null>(null);
  const [permissionsExpanded, setPermissionsExpanded] = useState(false);
  const [whisperExpanded, setWhisperExpanded] = useState(false);
  const [error, setError] = useState("");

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
  }, [setPermissions]);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let current = true;
    void whisperServerAPI
      .status(false)
      .then((next) => {
        if (current) setWhisper(next);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  const { active, needsSetup, missingScreen, missingAx, missingMic } = buddyActivity(
    state,
    permissions,
  );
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

  const missingCount = [missingScreen, missingAx, missingMic].filter(Boolean).length;

  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <span className="relative flex">
          <PopoverTrigger asChild>
            <IconButton
              label={needsSetup ? `${buddyName} controls (setup needed)` : `${buddyName} controls`}
            >
              <SlidersHorizontal />
            </IconButton>
          </PopoverTrigger>
          {active ? (
            <IndicatorDot state="working" className="top-0.5 right-0.5" />
          ) : needsSetup ? (
            <IndicatorDot state="waiting" className="top-0.5 right-0.5" />
          ) : null}
        </span>

        <PopoverContent side="bottom" align="end" kind="flush" size="xl" data-misty-layer-portal>
          <div className="shrink-0 p-(--ui-popup-inset)">
            <PopoverHeader
              title={
                <span className="inline-flex min-w-0 items-center gap-2">
                  <OverflowFadeText>{buddyName}</OverflowFadeText>
                  <RowTools>
                    <IconButton
                      label={`Rename ${buddyName}`}
                      onClick={() => {
                        setOpen(false);
                        setRenaming(true);
                      }}
                    >
                      <Pencil />
                    </IconButton>
                  </RowTools>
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

          <div className="misty-scrollbar-floating flex min-h-0 flex-1 flex-col gap-3 overflow-x-hidden overflow-y-auto p-(--ui-popup-inset)">
            {/* Primary controls */}
            <div className="flex items-center gap-2">
              <Button
                variant={state.visible ? "secondary" : "primary"}
                onClick={() =>
                  void buddyControls
                    .toggle()
                    .then(applyBuddy)
                    .catch((err) =>
                      setError(typeof err === "string" ? err : "Couldn't show or hide Buddy."),
                    )
                }
              >
                {state.visible ? "Hide from screen" : "Show on screen"}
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
          <div className="flex shrink-0 items-center justify-between gap-2 p-(--ui-popup-inset)">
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
      {renaming && (
        <RenameItemDialog
          key={buddyName}
          title={`Rename ${buddyName}`}
          fieldLabel="Name"
          initialName={buddyName}
          optional
          onConfirm={renameBuddy}
          onClose={() => setRenaming(false)}
        />
      )}
    </>
  );
}
