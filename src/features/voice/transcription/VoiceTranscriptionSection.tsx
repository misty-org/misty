// T3 Code VoiceSettingsPanel + SpeechLanguageSelect (3230a8a3, MIT © 2026 T3 Tools Inc.).
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Text, VoiceModelControl } from "@misty/ui";
import { whisperServerAPI, type WhisperServerStatus } from "@/features/computer-use";
import { DesktopSettingsRow as Row, openSettings } from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import {
  downloadModel,
  isLocalServer,
  languageOptions,
  readModels,
  useModelDownload,
  type VoiceModel,
} from "./local_models";

interface Catalog {
  status: WhisperServerStatus;
  models: VoiceModel[];
}

export function VoiceTranscriptionSection() {
  const transfer = useModelDownload();
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const revision = useRef<symbol | null>(null);
  const reload = useCallback(async () => {
    const id = Symbol();
    revision.current = id;
    setPending(true);
    try {
      // Read the host catalog and disk state without probing an endpoint.
      const [status, models] = await Promise.all([whisperServerAPI.status(false), readModels()]);
      if (id === revision.current) setCatalog({ status, models });
    } catch {
      if (id === revision.current) {
        setCatalog(null);
        setError("Local transcription settings require a Misty desktop host with Whisper support.");
      }
    } finally {
      if (id === revision.current) setPending(false);
    }
  }, []);
  const activeTransfer = transfer?.id;
  useEffect(() => {
    void reload();
    return () => {
      revision.current = null;
    };
  }, [reload, activeTransfer]);

  if (!catalog) {
    return (
      <Row label="Transcribe with" description={error || "Checking local speech models."}>
        <Button
          disabled={pending}
          onClick={() => {
            setError("");
            void reload();
          }}
        >
          Refresh
        </Button>
      </Row>
    );
  }

  const { status, models } = catalog;
  const { config } = status;
  const cli = config.mode === "cli";
  const loopback = !cli && isLocalServer(config.url);
  const serverLanguage = languageOptions.some((option) => option.value === config.language)
    ? config.language
    : "unknown";
  const disabled = pending || Boolean(transfer);
  const selected = cli
    ? models.find((item) => item.installed && item.id === config.model)
    : undefined;
  const multilingual = selected?.supportsTranslation === true;
  const fallback = models.find((item) => item.installed);
  const backend = !cli
    ? loopback
      ? "Local Whisper server"
      : "Configured Whisper server"
    : !status.cliBinaryAvailable
      ? "whisper-cli is missing"
      : (selected?.name ?? (fallback ? `${fallback.name} (fallback)` : "No installed model"));

  const configure = async (
    change:
      | { language: string }
      | { model: VoiceModel }
      | { translateDrafts: boolean }
      | { previewDrafts: boolean },
  ) => {
    if (disabled) return;
    setPending(true);
    setError("");
    const id = Symbol();
    revision.current = id;
    try {
      const latest = await whisperServerAPI.status(false);
      if (revision.current !== id) return;
      if (
        latest.config.mode !== config.mode ||
        latest.config.model !== config.model ||
        latest.config.language !== config.language ||
        latest.config.translateDrafts !== config.translateDrafts ||
        latest.config.previewDrafts !== config.previewDrafts ||
        latest.config.url !== config.url
      ) {
        setError(
          "Voice settings changed in another window. Check the current settings and try again.",
        );
        await reload();
        return;
      }
      let saved: WhisperServerStatus;
      if ("model" in change) {
        const model = change.model.id;
        if (!latest.cliBinaryAvailable || !latest.installedModels.includes(model)) {
          setError("Install whisper-cli and this model before selecting it.");
          await reload();
          return;
        }
        saved = await whisperServerAPI.configure({
          mode: "cli",
          model,
          language: change.model.supportsTranslation ? "auto" : "en",
        });
      } else if ("previewDrafts" in change) {
        if (!selected || typeof latest.config.previewDrafts !== "boolean") return;
        if (
          change.previewDrafts &&
          (!latest.cliBinaryAvailable || !latest.installedModels.includes(config.model))
        ) {
          setError("Install whisper-cli and this model before enabling previews.");
          await reload();
          return;
        }
        saved = await whisperServerAPI.configure(change);
      } else if ("translateDrafts" in change) {
        if (!multilingual || !latest.installedModels.includes(config.model)) return;
        saved = await whisperServerAPI.configure(change);
      } else {
        if (
          (!loopback && !multilingual) ||
          !languageOptions.some(({ value }) => value === change.language)
        )
          return;
        saved = await whisperServerAPI.configure({ language: change.language });
      }
      if (revision.current !== id) return;
      setCatalog({ status: saved, models });
      if (saved.config.mode === "external" && !saved.reachable) {
        setError("Language saved. Misty couldn't reach your local Whisper server.");
      }
    } catch {
      if (revision.current === id)
        setError("Couldn’t save this transcription setting. Refresh and try again.");
    } finally {
      if (revision.current === id) setPending(false);
    }
  };

  return (
    <>
      <Row
        label="Transcribe with"
        description={`Desktop Copilot on this computer uses ${backend}. Calls and shared voice channels have separate settings.`}
      >
        <Button onClick={() => openSettings("agents-computer-use", "Voice transcription")}>
          Copilot settings
        </Button>
      </Row>
      <Row
        label="Transcription language"
        description={
          multilingual
            ? "Choose the language you speak or let the local model detect it."
            : cli
              ? "Select a multilingual model for other languages and translation."
              : loopback
                ? "Choose a language your server supports. Saving checks the local connection without recording audio."
                : "Manage custom server connections in Desktop Copilot."
        }
      >
        {loopback || multilingual ? (
          <DropdownControl
            disabled={disabled}
            value={serverLanguage}
            options={
              serverLanguage !== "unknown"
                ? languageOptions
                : [
                    { value: "unknown", label: "Current server setting", disabled: true },
                    ...languageOptions,
                  ]
            }
            onValueChange={(language) => void configure({ language })}
          />
        ) : (
          <Text size="control" tone="muted">
            {cli ? "English" : "Server setting"}
          </Text>
        )}
      </Row>
      {selected && typeof config.previewDrafts === "boolean" && (
        <Row
          label="Preview dictation"
          description="Show recent words while you speak. Misty processes audio on this computer and inserts the full transcript when you finish. This uses more processing power."
        >
          <SwitchControl
            checked={config.previewDrafts}
            disabled={disabled || (!status.cliBinaryAvailable && !config.previewDrafts)}
            onChange={(previewDrafts) => void configure({ previewDrafts })}
          />
        </Row>
      )}
      {multilingual && (
        <Row
          label="Translate to English"
          description="Write English text when you dictate a draft in another language. Audio stays on this computer."
        >
          <SwitchControl
            checked={config.translateDrafts === true}
            disabled={disabled}
            onChange={(translateDrafts) => void configure({ translateDrafts })}
          />
        </Row>
      )}
      <Row
        label="Speech models"
        description={
          status.cliBinaryAvailable
            ? "Choose an installed model for local draft dictation with whisper-cli."
            : "Install whisper-cli on this computer, then refresh to select a model. Downloads only install the model files."
        }
      >
        <Button
          disabled={disabled}
          onClick={() => {
            setError("");
            void reload();
          }}
        >
          Refresh
        </Button>
      </Row>
      {models.map((model) => (
        <Row
          key={model.id}
          label={model.name}
          description={`${model.sizeMb} MB, ${model.installed ? "installed" : "available to download"}`}
          indent
        >
          <VoiceModelControl
            name={model.name}
            size={`${model.sizeMb} MB`}
            multilingual={model.supportsTranslation}
            state={
              selected?.id === model.id ? "selected" : model.installed ? "installed" : "available"
            }
            disabled={disabled || (model.installed && !status.cliBinaryAvailable)}
            progress={transfer?.id === model.id ? transfer.progress : undefined}
            onSelect={() => void configure({ model })}
            onDownload={() => {
              setError("");
              void downloadModel(model.id).catch(() =>
                setError(
                  "Couldn’t download this model. Check your connection and available space, then retry.",
                ),
              );
            }}
          />
        </Row>
      ))}
      {error && (
        <Text role="alert" size="meta" wrap tone="danger">
          {error}
        </Text>
      )}
    </>
  );
}
