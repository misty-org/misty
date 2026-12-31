import { Badge, Button, Input, OptionSelect } from "@misty-ui/desktop";
import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import {
  whisperServerAPI,
  type WhisperServerMode,
  type WhisperServerProtocol,
  type WhisperServerStatus,
} from "./buddyControlsHelpers";
import { formatRejection } from "./formatRejection";

export function WhisperServerSettings(props: { onError: (message: string) => void }) {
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
