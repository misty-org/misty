import type { ReactNode } from "react";
import {
  AlertTriangle,
  AudioLines,
  Check,
  ExternalLink,
  Mic,
  MousePointerClick,
  RefreshCw,
  ScanEye,
  type LucideIcon,
} from "lucide-react";
import { Badge, Button, Surface, Text } from "@misty-ui/desktop";
import type {
  MicrophonePermissionState,
  ScreenRecordingCheck,
  WhisperServerStatus,
} from "./buddyControlsHelpers";
import { BuddyAppDrag, type BuddyAppDragActions, type BuddyAppIdentity } from "./BuddyAppDrag";
import { BuddyIconLabel } from "./BuddyFold";
import { WhisperSetupControls } from "./WhisperSetupControls";

function StepHeading({
  icon,
  title,
  state,
}: {
  icon: LucideIcon;
  title: string;
  state: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-2">
      <BuddyIconLabel icon={icon} heading>
        {title}
      </BuddyIconLabel>
      {state}
    </div>
  );
}

function GrantBadge({ granted }: { granted: boolean }) {
  return granted ? <Badge tone="green">Allowed</Badge> : <Badge tone="amber">Not granted</Badge>;
}

function CaptureResult({ result }: { result: ScreenRecordingCheck }) {
  return (
    <div
      className={`flex items-start gap-2 rounded-lg border px-3 py-2 ${
        result.captureOk
          ? "border-tone-green/35 bg-tone-green/10"
          : "border-tone-amber/35 bg-tone-amber/10"
      }`}
    >
      {result.captureOk ? (
        <Check aria-hidden className="mt-0.5 text-tone-green" />
      ) : (
        <AlertTriangle aria-hidden className="mt-0.5 text-tone-amber" />
      )}
      <div className="flex flex-col gap-0.5">
        {result.error ? (
          <Text bare size="caption" weight="semibold" tone="bright">
            {result.error}
          </Text>
        ) : null}
        <Text bare size="caption" tone="muted" wrap>
          {result.hint}
        </Text>
      </div>
    </div>
  );
}

export function ScreenRecordingStep({
  app,
  granted,
  busy,
  checkResult,
  drag,
  onVerify,
  onRelaunch,
}: {
  app: BuddyAppIdentity;
  granted: boolean;
  busy: boolean;
  checkResult: ScreenRecordingCheck | null;
  drag: BuddyAppDragActions;
  onVerify: () => void;
  onRelaunch: () => void;
}) {
  return (
    <>
      <StepHeading
        icon={ScanEye}
        title="Screen & System Audio Recording"
        state={<GrantBadge granted={granted} />}
      />
      <Text bare size="meta" tone="muted" wrap>
        Lets Buddy see what is on your screen (unless you turn on Private mode).
      </Text>

      <BuddyAppDrag app={app} paneLabel="Screen & System Audio Recording" busy={busy} {...drag} />

      <div className="flex flex-col gap-2 rounded-xl border border-tone-amber/25 bg-tone-amber/5 p-3">
        <div className="flex items-center justify-between gap-2">
          <Text size="caption" weight="semibold" tone="bright">
            Already see {app.appName} toggled ON?
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              icon={RefreshCw}
              disabled={busy}
              onClick={onVerify}
            >
              Verify capture
            </Button>
            <Button size="sm" variant="primary" disabled={busy} onClick={onRelaunch}>
              Restart Misty
            </Button>
          </div>
        </div>
        <Text bare size="caption" tone="muted" wrap>
          macOS caches Screen Recording until the app restarts — and rebuilt dev apps can leave a
          stale toggle ON. Click <strong>Restart Misty</strong> first; if it still says Not granted,
          click <strong>Reset stale entry</strong> above and drag <strong>{app.appName}</strong>{" "}
          back in.
        </Text>
      </div>

      {checkResult ? <CaptureResult result={checkResult} /> : null}
    </>
  );
}

export function AccessibilityStep({
  app,
  granted,
  busy,
  drag,
}: {
  app: BuddyAppIdentity;
  granted: boolean;
  busy: boolean;
  drag: BuddyAppDragActions;
}) {
  return (
    <>
      <StepHeading
        icon={MousePointerClick}
        title="Accessibility"
        state={<GrantBadge granted={granted} />}
      />
      <Text bare size="meta" tone="muted" wrap>
        Lets Buddy inspect buttons and text fields in Background mode and perform actions in Drive
        mode. This updates live as soon as macOS enables it.
      </Text>
      <BuddyAppDrag app={app} paneLabel="Accessibility" busy={busy} {...drag} />
    </>
  );
}

export function MicrophoneStep({
  granted,
  micState,
  busy,
  onAllow,
  onOpenSettings,
}: {
  granted: boolean;
  micState: MicrophonePermissionState;
  busy: boolean;
  onAllow: () => void;
  onOpenSettings: () => void;
}) {
  return (
    <>
      <StepHeading
        icon={Mic}
        title="Microphone"
        state={
          granted ? (
            <Badge tone="green">Allowed</Badge>
          ) : micState === "denied" ? (
            <Badge tone="red">Denied</Badge>
          ) : (
            <Badge tone="amber">Not allowed yet</Badge>
          )
        }
      />
      <Text bare size="meta" tone="muted" wrap>
        Needed only for voice commands in Buddy. Audio is transcribed locally by your Whisper server
        or whisper-cli.
      </Text>
      <Surface tone="page" edge="hairline" radius="xl" className="flex items-center gap-2 p-3">
        <Button
          variant={granted ? "secondary" : "primary"}
          disabled={busy || granted}
          onClick={onAllow}
        >
          {granted ? "Microphone allowed" : "Allow Microphone"}
        </Button>
        <Button variant="quiet" icon={ExternalLink} disabled={busy} onClick={onOpenSettings}>
          Open Microphone Settings
        </Button>
      </Surface>
    </>
  );
}

export function WhisperStep({
  ready,
  grants,
  onStatusChange,
  onError,
  onNavigate,
}: {
  ready: boolean;
  grants: { label: string; ok: boolean }[];
  onStatusChange: (status: WhisperServerStatus) => void;
  onError: (message: string) => void;
  onNavigate: () => void;
}) {
  return (
    <>
      <StepHeading
        icon={AudioLines}
        title="Local Whisper & Readiness"
        state={
          ready ? <Badge tone="green">Ready</Badge> : <Badge variant="outline">Optional</Badge>
        }
      />
      <div className="grid grid-cols-3 gap-2">
        {grants.map((grant) => (
          <Surface
            key={grant.label}
            tone="workspace"
            edge="hairline"
            radius="lg"
            className="flex items-center justify-between gap-1.5 px-2.5 py-2"
          >
            <Text size="caption" tone="bright">
              {grant.label}
            </Text>
            {grant.ok ? (
              <Check aria-hidden className="text-tone-green" />
            ) : (
              <AlertTriangle aria-hidden className="text-tone-amber" />
            )}
          </Surface>
        ))}
      </div>
      <Surface tone="page" edge="hairline" radius="xl" className="p-3">
        <WhisperSetupControls
          onStatusChange={onStatusChange}
          onError={onError}
          onNavigate={onNavigate}
        />
      </Surface>
    </>
  );
}
