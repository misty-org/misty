import { Volume2 } from "lucide-react";
import {
  Button,
  IconButton,
  ListRow,
  notify,
  OptionSelect,
  PaneLoading,
  SettingsRow,
  SkeletonControl,
  Text,
} from "@misty/ui";
import { previewVoice, useVoiceModel, useVoices, type Voice } from "@/features/voice";
import { requestOpenExplore } from "@/shared/lib/open_explore";

const languageNames = (() => {
  try {
    return new Intl.DisplayNames(undefined, { type: "language" });
  } catch {
    return undefined;
  }
})();

const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

export function voiceLine(voice: Voice) {
  const language = voice.language ? (languageNames?.of(voice.language) ?? voice.language) : "";
  return [voice.gender ? capital(voice.gender) : "", language].filter(Boolean).join(", ");
}

export function AgentVoicePicker({
  id,
  name,
  voice,
  disabled,
  onChange,
}: {
  id?: string;
  name: string;
  voice: string | undefined;
  disabled?: boolean;
  onChange(voice: string): void;
}) {
  const voiceModel = useVoiceModel();
  const ready = Boolean(voiceModel?.installed);
  const { voices, error, retry } = useVoices(ready);
  const sample = `Hi, I'm ${name.trim() || "your agent"}. This is how I sound.`;
  const hear = (item: Voice) =>
    void previewVoice(item.key, sample).catch((reason: unknown) =>
      notify({ message: String(reason), tone: "error" }),
    );

  if (!voiceModel) return <PaneLoading label="Checking voices" inline />;
  if (!voiceModel.runsHere) return null;
  if (!ready)
    return (
      <div className="grid justify-items-start gap-2">
        <Text size="meta" tone="muted" wrap>
          Agents speak with a voice model from Explore.
        </Text>
        <Button onClick={() => requestOpenExplore("speech")}>Get a voice</Button>
      </div>
    );
  if (error || !voices)
    return (
      <PaneLoading label="Listing voices" what="Voices" inline error={error} onRetry={retry} />
    );
  return (
    <div id={id} role="group" aria-label="Voice" className="grid max-h-64 overflow-y-auto">
      {voices.map((item) => (
        <ListRow
          key={item.key}
          label={item.name}
          description={voiceLine(item)}
          checked={item.key === voice}
          disabled={disabled}
          onOpen={() => onChange(item.key)}
          trailing={
            <IconButton label={`Hear ${item.name}`} disabled={disabled} onClick={() => hear(item)}>
              <Volume2 />
            </IconButton>
          }
        />
      ))}
    </div>
  );
}

export function AgentVoiceRow({
  name,
  voice,
  disabled,
  onChange,
}: {
  name: string;
  voice: string | undefined;
  disabled?: boolean;
  onChange(voice: string): void;
}) {
  const voiceModel = useVoiceModel();
  const ready = Boolean(voiceModel?.installed);
  const { voices, error, retry } = useVoices(ready);
  if (voiceModel && !voiceModel.runsHere) return null;
  const picked = voices?.find((item) => item.key === voice);
  const sample = `Hi, I'm ${name.trim() || "your agent"}. This is how I sound.`;
  const hear = (item: Voice) =>
    void previewVoice(item.key, sample).catch((reason: unknown) =>
      notify({ message: String(reason), tone: "error" }),
    );
  return (
    <SettingsRow label="Voice">
      {!voiceModel ? (
        <SkeletonControl kind="select" className="w-56" />
      ) : !ready ? (
        <Button type="button" onClick={() => requestOpenExplore("speech")}>
          Get a voice
        </Button>
      ) : error ? (
        <PaneLoading label="Listing voices" what="Voices" row error={error} onRetry={retry} />
      ) : !voices ? (
        <SkeletonControl kind="select" className="w-56" />
      ) : (
        <>
          <IconButton
            type="button"
            label={picked ? `Hear ${picked.name}` : "Hear this voice"}
            disabled={disabled || !picked}
            onClick={() => picked && hear(picked)}
          >
            <Volume2 />
          </IconButton>
          <OptionSelect
            aria-label="Voice"
            className="w-56"
            value={picked ? picked.key : ""}
            placeholder="Pick a voice"
            options={voices.map((item) => ({ value: item.key, label: item.name }))}
            disabled={disabled}
            onValueChange={onChange}
          />
        </>
      )}
    </SettingsRow>
  );
}
