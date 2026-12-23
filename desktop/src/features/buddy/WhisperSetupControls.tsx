import { useCallback, useEffect, useState } from "react";
import { Badge, Button, Input, OptionSelect, Surface, Text } from "@misty/ui";
import { openSettings } from "@/features/settings";
import {
  whisperServerAPI,
  type WhisperServerMode,
  type WhisperServerProtocol,
  type WhisperServerStatus,
} from "./buddy_controls";

function formatRejection(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message.trim()) return err.message;
  return fallback;
}

export interface WhisperSetupControlsProps {
  /** Called whenever status changes so parent summaries stay live. */
  onStatusChange?: (status: WhisperServerStatus) => void;
  /** Called on save/probe errors. */
  onError?: (message: string) => void;
  /** Tighter spacing for the top-right Buddy popover. */
  compact?: boolean;
  /** Optional hook after clicking "Manage models" (e.g. closing a popover). */
  onNavigate?: () => void;
}

export function WhisperSetupControls({
  onStatusChange,
  onError,
  compact = false,
  onNavigate,
}: WhisperSetupControlsProps) {
  const [whisper, setWhisper] = useState<WhisperServerStatus | null>(null);
  const [urlDraft, setUrlDraft] = useState("http://127.0.0.1:8178");
  const [modelDraft, setModelDraft] = useState("whisper-1");
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState("");

  const sync = useCallback(
    (next: WhisperServerStatus) => {
      setWhisper(next);
      setUrlDraft(next.config.url);
      setModelDraft(next.config.model);
      onStatusChange?.(next);
    },
    [onStatusChange],
  );

  const reportError = useCallback(
    (message: string) => {
      setLocalError(message);
      onError?.(message);
    },
    [onError],
  );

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
    setLocalError("");
    void whisperServerAPI
      .configure(patch)
      .then(sync, (err) => reportError(formatRejection(err, "Couldn't save Whisper settings.")))
      .finally(() => setBusy(false));
  };

  const testConnection = () => {
    setBusy(true);
    setLocalError("");
    void whisperServerAPI
      .status(true)
      .then(
        (next) => {
          sync(next);
          if (next.probeError) reportError(next.probeError);
        },
        (err) => reportError(formatRejection(err, "Couldn't reach the Whisper server.")),
      )
      .finally(() => setBusy(false));
  };

  const readyBadge = (() => {
    if (!whisper) return null;
    if (mode === "external") {
      if (whisper.reachable && whisper.probeLatencyMs !== null) {
        return <Badge tone="green">Connected ({whisper.probeLatencyMs} ms)</Badge>;
      }
      if (whisper.reachable) return <Badge tone="green">Connected</Badge>;
      if (whisper.probeError) return <Badge tone="amber">Unreachable</Badge>;
      return <Badge variant="outline">Not tested</Badge>;
    }
    if (!whisper.cliBinaryAvailable) return <Badge tone="amber">whisper-cli missing</Badge>;
    if (whisper.installedModels.length === 0) return <Badge tone="amber">No models</Badge>;
    return <Badge tone="green">{whisper.installedModels.length} model(s)</Badge>;
  })();

  const hasPendingChanges =
    whisper !== null &&
    (urlDraft.trim() !== whisper.config.url || modelDraft.trim() !== whisper.config.model);

  return (
    <div className={compact ? "flex flex-col gap-2.5" : "flex flex-col gap-3"}>
      <div className="flex flex-col gap-1">
        <div className="flex items-center justify-between gap-2">
          <Text bare size="caption" weight="medium" tone="muted">
            Backend
          </Text>
          {readyBadge}
        </div>
        <OptionSelect
          aria-label="Voice transcription backend"
          disabled={busy}
          value={mode}
          onValueChange={(next) => applyPatch({ mode: next as WhisperServerMode })}
          options={[
            { value: "external", label: "Local Whisper server" },
            { value: "cli", label: "Local whisper-cli" },
          ]}
        />
      </div>

      {mode === "external" ? (
        <>
          <div className="flex flex-col gap-1">
            <Text bare size="caption" weight="medium" tone="muted">
              Server URL
            </Text>
            <Input
              aria-label="Whisper server URL"
              value={urlDraft}
              onChange={(event) => setUrlDraft(event.target.value)}
              placeholder="http://127.0.0.1:8178"
            />
          </div>

          <div className="grid grid-cols-2 gap-2.5">
            <div className="flex min-w-0 flex-col gap-1">
              <Text bare size="caption" weight="medium" tone="muted">
                API format
              </Text>
              <OptionSelect
                aria-label="Whisper API format"
                disabled={busy}
                value={protocol}
                onValueChange={(next) => applyPatch({ protocol: next as WhisperServerProtocol })}
                options={[
                  { value: "auto", label: "Auto-detect" },
                  { value: "whisper_cpp", label: "whisper.cpp" },
                  { value: "openai", label: "OpenAI-compat" },
                ]}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Text bare size="caption" weight="medium" tone="muted">
                Model
              </Text>
              <Input
                aria-label="Transcription model"
                value={modelDraft}
                onChange={(event) => setModelDraft(event.target.value)}
                placeholder="whisper-1"
              />
            </div>
          </div>

          <div className="flex items-center justify-between gap-2 pt-0.5">
            <Text size="caption" tone="muted" wrap className="min-w-0 flex-1">
              Supports whisper.cpp and OpenAI-compatible endpoints.
            </Text>
            <div className="flex shrink-0 items-center gap-1.5">
              <Button size="sm" variant="quiet" disabled={busy} onClick={testConnection}>
                Test
              </Button>
              <Button
                size="sm"
                variant={hasPendingChanges ? "primary" : "secondary"}
                disabled={busy}
                onClick={() => applyPatch({ url: urlDraft, model: modelDraft })}
              >
                Save
              </Button>
            </div>
          </div>
        </>
      ) : (
        <Surface
          tone="workspace"
          edge="hairline"
          radius="lg"
          className="flex items-center justify-between gap-3 px-3 py-2.5"
        >
          <Text size="caption" tone="muted" wrap className="min-w-0 flex-1">
            {whisper?.cliBinaryAvailable
              ? whisper.installedModels.length > 0
                ? `Using local whisper-cli (${whisper.installedModels.join(", ")}).`
                : "whisper-cli found — download a speech model to enable local voice."
              : "Install whisper-cli (e.g. brew install whisper-cpp), then download a model."}
          </Text>
          <Button
            size="sm"
            variant="secondary"
            className="shrink-0"
            onClick={() => {
              onNavigate?.();
              openSettings("voice-audio", "Speech models");
            }}
          >
            Models
          </Button>
        </Surface>
      )}

      {localError ? (
        <Text size="caption" tone="danger" wrap>
          {localError}
        </Text>
      ) : null}
    </div>
  );
}
