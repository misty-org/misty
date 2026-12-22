// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong) and
// Freefall (MIT, Copyright (c) 2026 Walid Boulanouar).
import { Check } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import { BuddyAdvancedPanel } from "./BuddyAdvancedPanel";
import {
  Badge,
  Button,
  Input,
  OptionSelect,
  PaneLoading,
  Switch,
  Text,
  useNotice,
  type FreefallMode,
} from "@misty/ui";
import {
  computerUseAPI,
  desktopCopilotAPI,
  whisperServerAPI,
  type ComputerUsePermissionKind,
  type ComputerUsePermissions,
  type DesktopCopilotConfigPatch,
  type DesktopCopilotSnapshot,
  type WhisperServerMode,
  type WhisperServerProtocol,
  type WhisperServerStatus,
} from "./computer_use_attachment";
import {
  ComputerUseOnboarding,
  type ComputerUseOnboardingStep,
} from "./ComputerUseOnboarding";

function formatRejection(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message.trim()) return err.message;
  return fallback;
}

function Grant(props: {
  label: string;
  granted: boolean | undefined;
  checkError: string | null;
  actionLabel?: string;
  onOpen(): void;
  onRetry(): void;
}) {
  return (
    <DesktopSettingsRow label={props.label}>
      {props.granted === undefined ? (
        <PaneLoading
          label="Checking permissions"
          what="the permission check"
          row
          error={props.checkError}
          onRetry={props.onRetry}
        />
      ) : props.granted ? (
        <Text bare size="control" tone="muted" className="inline-flex items-center gap-1.5">
          <Check aria-hidden />
          Allowed
        </Text>
      ) : (
        <Button onClick={props.onOpen}>{props.actionLabel ?? "Open System Settings"}</Button>
      )}
    </DesktopSettingsRow>
  );
}

function ComputerUseModeSettings(props: { onError: (message: string) => void }) {
  const [copilot, setCopilot] = useState<DesktopCopilotSnapshot | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void desktopCopilotAPI
      .state()
      .then((next) => {
        if (active) setCopilot(next);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const update = (patch: DesktopCopilotConfigPatch) => {
    setBusy(true);
    void desktopCopilotAPI
      .setConfig(patch)
      .then(setCopilot, (err) =>
        props.onError(formatRejection(err, "Couldn't update Desktop Copilot settings.")),
      )
      .finally(() => setBusy(false));
  };

  const mode: FreefallMode = copilot?.mode ?? "background";
  const driveConsent = copilot?.driveConsent ?? false;
  const privateMode = copilot?.privateMode ?? false;
  const speakReplies = copilot?.speakReplies ?? false;

  return (
    <>
      <DesktopSettingsRow
        label="Buddy"
        description="Voice & screen assistant with Background, Dry-run, Guide, and Drive modes."
      >
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            onClick={() =>
              void computerUseAPI
                .previewCursor()
                .catch(() => props.onError("Couldn't preview Buddy's cursor."))
            }
          >
            Preview cursor
          </Button>
          <Button
            onClick={() =>
              void desktopCopilotAPI
                .toggle()
                .then(setCopilot, (err) =>
                  props.onError(formatRejection(err, "Buddy couldn't open.")),
                )
            }
          >
            Toggle floating bar
          </Button>
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Control mode"
        description="Background acts via Accessibility without moving your pointer; Dry-run previews without clicking; Guide draws and explains."
      >
        <OptionSelect
          aria-label="Buddy control mode"
          className="w-44"
          disabled={busy}
          value={mode}
          onValueChange={(next) => update({ mode: next as FreefallMode })}
          options={[
            { value: "background", label: "Background" },
            { value: "dry_run", label: "Dry-run" },
            { value: "guide", label: "Guide" },
            {
              value: "drive",
              label: driveConsent ? "Drive" : "Drive (locked)",
              disabled: !driveConsent,
              reason: driveConsent ? undefined : "Turn on Allow Drive mode below first.",
            },
          ]}
        />
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Allow Drive mode"
        description="Let Desktop Copilot use your real mouse and keyboard. Moving your mouse or pressing Esc twice takes over immediately."
      >
        <Switch
          aria-label="Allow Drive mode"
          disabled={busy}
          checked={driveConsent}
          onCheckedChange={(checked) => update({ driveConsent: checked })}
        />
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Private mode"
        description="Share only the active app's Accessibility tree — never capture your whole display."
      >
        <Switch
          aria-label="Private mode"
          disabled={busy}
          checked={privateMode}
          onCheckedChange={(checked) => update({ privateMode: checked })}
        />
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Speak replies"
        description="Speak short replies aloud on-device with no API key or network. Press Esc or start voice to stop."
      >
        <Switch
          aria-label="Speak replies"
          disabled={busy}
          checked={speakReplies}
          onCheckedChange={(checked) => update({ speakReplies: checked })}
        />
      </DesktopSettingsRow>
    </>
  );
}

function WhisperServerSettings(props: { onError: (message: string) => void }) {
  const [whisper, setWhisper] = useState<WhisperServerStatus | null>(null);
  const [urlDraft, setUrlDraft] = useState("http://127.0.0.1:8178");
  const [modelDraft, setModelDraft] = useState("whisper-1");
  const [busy, setBusy] = useState(false);

  const sync = useCallback((next: WhisperServerStatus) => {
    setWhisper(next);
    setUrlDraft(next.config.url);
    setModelDraft(next.config.model);
  }, []);

  useEffect(() => {
    let active = true;
    void whisperServerAPI
      .status(false)
      .then((next) => {
        if (active) sync(next);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [sync]);

  const mode: WhisperServerMode = whisper?.config.mode ?? "external";
  const protocol: WhisperServerProtocol = whisper?.config.protocol ?? "auto";

  const applyPatch = (patch: Partial<WhisperServerStatus["config"]>) => {
    setBusy(true);
    void whisperServerAPI
      .configure(patch)
      .then(sync, (err) => props.onError(formatRejection(err, "Couldn't save Whisper settings.")))
      .finally(() => setBusy(false));
  };

  const testConnection = () => {
    setBusy(true);
    void whisperServerAPI
      .status(true)
      .then(
        (next) => {
          sync(next);
          if (next.probeError) props.onError(next.probeError);
        },
        (err) => props.onError(formatRejection(err, "Couldn't reach the Whisper server.")),
      )
      .finally(() => setBusy(false));
  };

  return (
    <>
      <DesktopSettingsRow
        label="Voice transcription"
        description="Point to your own running local Whisper server for sub-300 ms voice commands, or use whisper-cli."
      >
        <OptionSelect
          aria-label="Voice transcription backend"
          className="w-44"
          disabled={busy}
          value={mode}
          onValueChange={(next) => applyPatch({ mode: next as WhisperServerMode })}
          options={[
            { value: "external", label: "Local Whisper server" },
            { value: "cli", label: "Local whisper-cli" },
          ]}
        />
      </DesktopSettingsRow>

      {mode === "external" ? (
        <>
          <DesktopSettingsRow
            label="Whisper server URL"
            description="Supports whisper.cpp (/inference) and OpenAI-compatible servers (/v1/audio/transcriptions)."
          >
            <div className="flex items-center gap-2">
              <Input
                aria-label="Whisper server URL"
                className="w-56"
                value={urlDraft}
                onChange={(event) => setUrlDraft(event.target.value)}
                placeholder="http://127.0.0.1:8178"
              />
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() => applyPatch({ url: urlDraft })}
              >
                Save
              </Button>
              <Button variant="quiet" disabled={busy} onClick={testConnection}>
                Test
              </Button>
            </div>
          </DesktopSettingsRow>
          <DesktopSettingsRow label="Server API format">
            <div className="flex items-center gap-2">
              {whisper?.reachable && whisper.probeLatencyMs !== null ? (
                <Badge tone="green">Connected ({whisper.probeLatencyMs} ms)</Badge>
              ) : whisper?.probeError ? (
                <Badge tone="amber">Unreachable</Badge>
              ) : null}
              <OptionSelect
                aria-label="Whisper API format"
                className="w-44"
                disabled={busy}
                value={protocol}
                onValueChange={(next) => applyPatch({ protocol: next as WhisperServerProtocol })}
                options={[
                  { value: "auto", label: "Auto-detect" },
                  { value: "whisper_cpp", label: "whisper.cpp" },
                  { value: "openai", label: "OpenAI-compatible" },
                ]}
              />
            </div>
          </DesktopSettingsRow>
          <DesktopSettingsRow
            label="Transcription model"
            description="Sent as the model field for OpenAI-compatible servers (e.g. whisper-1 or large-v3-turbo)."
          >
            <div className="flex items-center gap-2">
              <Input
                aria-label="Transcription model"
                className="w-44"
                value={modelDraft}
                onChange={(event) => setModelDraft(event.target.value)}
                placeholder="whisper-1"
              />
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() => applyPatch({ model: modelDraft })}
              >
                Save
              </Button>
            </div>
          </DesktopSettingsRow>
        </>
      ) : null}
    </>
  );
}

export function ComputerUseSection() {
  const [status, setStatus] = useState<ComputerUsePermissions>();
  const [error, setError] = useState("");
  const [checkError, setCheckError] = useState<string | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState<ComputerUseOnboardingStep | null>(null);
  const load = useCallback(() => {
    computerUseAPI.permissions().then(
      (permissions) => {
        setStatus(permissions);
        setCheckError(null);
      },
      () => setCheckError("The permissions couldn't be checked."),
    );
  }, []);
  const retry = () => {
    setCheckError(null);
    load();
  };
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);
  const open = (kind: ComputerUsePermissionKind) =>
    computerUseAPI.openSettings(kind).catch(() => setError("System Settings couldn't open."));
  const openOnboarding = (step?: ComputerUseOnboardingStep) => {
    setOnboardingStep(step ?? null);
    setOnboardingOpen(true);
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });

  const copilotRows = (
    <>
      <ComputerUseModeSettings onError={setError} />
      <WhisperServerSettings onError={setError} />
      <BuddyAdvancedPanel onError={setError} />
      <DesktopSettingsRow label="Stop screen control">
        <Button
          onClick={() => void computerUseAPI.stop().catch(() => setError("Couldn't stop it."))}
        >
          Stop all (Esc ×2)
        </Button>
      </DesktopSettingsRow>
    </>
  );

  if (status && !status.osPermissionsRequired) {
    return (
      <>
        <DesktopSettingsRow label="Permissions">
          <Text size="control" tone="muted">
            None needed
          </Text>
        </DesktopSettingsRow>
        {copilotRows}
      </>
    );
  }
  return (
    <>
      <DesktopSettingsRow
        label="Guided permission setup"
        description="Drag Misty directly into macOS System Settings, verify capture, or reset a stale toggle."
      >
        <div className="flex items-center gap-2">
          <Button variant="primary" onClick={() => openOnboarding()}>
            Set up permissions
          </Button>
          {status && !status.screenRecording ? (
            <Button
              variant="secondary"
              onClick={() =>
                void computerUseAPI
                  .relaunch()
                  .catch(() => setError("Couldn't restart Misty."))
              }
            >
              Restart Misty
            </Button>
          ) : null}
        </div>
      </DesktopSettingsRow>
      <Grant
        label="Screen Recording"
        granted={status?.screenRecording}
        checkError={checkError}
        actionLabel="Set up"
        onOpen={() => openOnboarding("screenRecording")}
        onRetry={retry}
      />
      <Grant
        label="Accessibility"
        granted={status?.accessibility}
        checkError={checkError}
        actionLabel="Set up"
        onOpen={() => openOnboarding("accessibility")}
        onRetry={retry}
      />
      <Grant
        label="Microphone"
        granted={status ? status.microphone === "granted" : undefined}
        checkError={checkError}
        onOpen={() => void open("microphone")}
        onRetry={retry}
      />
      {copilotRows}
      <ComputerUseOnboarding
        open={onboardingOpen}
        onOpenChange={setOnboardingOpen}
        initialStep={onboardingStep}
        permissions={status ?? null}
        onPermissionsChange={setStatus}
      />
    </>
  );
}
