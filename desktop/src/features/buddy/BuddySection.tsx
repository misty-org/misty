import { Check } from "lucide-react";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import { AmbientMusicSettings } from "./AmbientMusicSettings";
import { BuddyAdvancedPanel } from "./BuddyAdvancedPanel";
import {
  Button,
  Input,
  OptionSelect,
  PaneLoading,
  Switch,
  Text,
  useNotice,
  type BuddyMode,
} from "@misty-ui/desktop";
import {
  buddyPermissionsAPI,
  buddyControls,
  type BuddyPermissionKind,
  type BuddyPermissions,
  type BuddyConfigPatch,
  type BuddySnapshot,
} from "./buddyControlsHelpers";
import { BuddyOnboarding, type BuddyOnboardingStep } from "./BuddyOnboarding";
import { renameBuddy, useBuddyName } from "./buddyState";
import { formatRejection } from "./formatRejection";
import { WhisperServerSettings } from "./WhisperServerSettings";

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

function BuddyModeSettings(props: { onError: (message: string) => void }) {
  const [buddy, setBuddy] = useState<BuddySnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const buddyName = useBuddyName();
  const [nameDraft, setNameDraft] = useState(buddyName);
  const [savingName, setSavingName] = useState(false);

  useEffect(() => {
    setNameDraft(buddyName);
  }, [buddyName]);

  const saveName = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = nameDraft.trim();
    if (savingName || (trimmed || "Buddy") === buddyName) return;
    setSavingName(true);
    try {
      const saved = await renameBuddy(trimmed);
      setNameDraft(saved || "Buddy");
    } catch (err) {
      props.onError(formatRejection(err, "Couldn't rename Buddy."));
    } finally {
      setSavingName(false);
    }
  };

  useEffect(() => {
    let active = true;
    void buddyControls
      .state()
      .then((next) => {
        if (active) setBuddy(next);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const update = (patch: BuddyConfigPatch) => {
    setBusy(true);
    void buddyControls
      .setConfig(patch)
      .then(setBuddy, (err) =>
        props.onError(formatRejection(err, "Couldn't update Buddy settings.")),
      )
      .finally(() => setBusy(false));
  };

  const mode: BuddyMode = buddy?.mode ?? "background";
  const driveConsent = buddy?.driveConsent ?? false;
  const privateMode = buddy?.privateMode ?? false;
  const speakReplies = buddy?.speakReplies ?? false;

  return (
    <>
      <DesktopSettingsRow
        label="Name"
        description="Custom display name synced with your account. Clear to reset to Buddy."
      >
        <form
          className="flex min-w-0 items-center gap-2"
          onSubmit={(event) => void saveName(event)}
        >
          <Input
            aria-label="Buddy name"
            className="w-56 min-w-0"
            maxLength={40}
            value={nameDraft}
            placeholder="Buddy"
            disabled={savingName}
            onChange={(event) => setNameDraft(event.target.value)}
          />
          <Button
            type="submit"
            variant="secondary"
            disabled={savingName || (nameDraft.trim() || "Buddy") === buddyName}
          >
            Save
          </Button>
        </form>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label={buddyName}
        description="Voice & screen assistant with Background, Dry-run, Guide, and Drive modes."
      >
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            onClick={() =>
              void buddyPermissionsAPI
                .previewCursor()
                .catch(() => props.onError("Couldn't preview Buddy's cursor."))
            }
          >
            Preview cursor
          </Button>
          <Button
            onClick={() =>
              void buddyControls
                .toggle()
                .then(setBuddy, (err) =>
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
          onValueChange={(next) => update({ mode: next as BuddyMode })}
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
        description="Let Buddy use your real mouse and keyboard. Moving your mouse or pressing Esc twice takes over immediately."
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

export function BuddySection() {
  const [status, setStatus] = useState<BuddyPermissions>();
  const [error, setError] = useState("");
  const [checkError, setCheckError] = useState<string | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState<BuddyOnboardingStep | null>(null);
  const load = useCallback(() => {
    buddyPermissionsAPI.permissions().then(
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
  const open = (kind: BuddyPermissionKind) =>
    buddyPermissionsAPI.openSettings(kind).catch(() => setError("System Settings couldn't open."));
  const openOnboarding = (step?: BuddyOnboardingStep) => {
    setOnboardingStep(step ?? null);
    setOnboardingOpen(true);
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });

  const buddyRows = (
    <>
      <BuddyModeSettings onError={setError} />
      <WhisperServerSettings onError={setError} />
      <BuddyAdvancedPanel onError={setError} />
      <AmbientMusicSettings />
      <DesktopSettingsRow label="Stop screen control">
        <Button
          onClick={() => void buddyPermissionsAPI.stop().catch(() => setError("Couldn't stop it."))}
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
        {buddyRows}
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
                void buddyPermissionsAPI.relaunch().catch(() => setError("Couldn't restart Misty."))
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
      {buddyRows}
      <BuddyOnboarding
        open={onboardingOpen}
        onOpenChange={setOnboardingOpen}
        initialStep={onboardingStep}
        permissions={status ?? null}
        onPermissionsChange={setStatus}
      />
    </>
  );
}
