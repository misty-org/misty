import { useMemo } from "react";
import { AudioLines, Mic, MicOff, PhoneOff, Volume2, VolumeX } from "lucide-react";
import {
  ActionBar,
  Button,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { useSavedCallVoice, type VoiceChoice } from "./callVoiceSetting";

const COMPUTER_VOICE = "default";

const pickVoice = (next: string) =>
  useSavedCallVoice.getState().set(next === COMPUTER_VOICE ? "" : next);

/** The controls of a call that goes on: the agent's voice, the microphone, and ending it. */
export function VoiceCallControls({
  connected,
  voices,
  muted,
  silent,
  onMute,
  onSilence,
  onEnd,
}: {
  /** Until the call has connected, it can only be ended. */
  connected: boolean;
  voices: readonly VoiceChoice[];
  muted: boolean;
  silent: boolean;
  onMute(): void;
  onSilence(): void;
  onEnd(): void;
}) {
  const voice = useSavedCallVoice((s) => s.value) || COMPUTER_VOICE;
  const voiceChoices = useMemo(() => {
    const own = (navigator.language || "en").split("-")[0];
    const spoken = voices.filter(({ language }) => language.split("-")[0] === own);
    return spoken.length ? spoken : voices;
  }, [voices]);
  const silenceLabel = silent ? "Unmute agent voice" : "Mute agent voice";
  const SilenceIcon = silent ? VolumeX : Volume2;

  const items: ActionBarItem[] = [];
  if (connected && voiceChoices.length)
    items.push({
      id: "voice",
      icon: AudioLines,
      label: "Agent voice",
      priority: 1,
      render: () => (
        <Select value={voice} onValueChange={pickVoice}>
          <SelectTrigger className="w-36">
            <SelectValue placeholder="System voice" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={COMPUTER_VOICE} label="System default" />
            {voiceChoices.map(({ name }) => (
              <SelectItem key={name} value={name} label={name} />
            ))}
          </SelectContent>
        </Select>
      ),
      menu: (
        <MenuRadioGroup value={voice} onValueChange={pickVoice}>
          <MenuRadioItem value={COMPUTER_VOICE} label="System default" />
          {voiceChoices.map(({ name }) => (
            <MenuRadioItem key={name} value={name} label={name} />
          ))}
        </MenuRadioGroup>
      ),
    });
  if (connected)
    items.push(
      {
        id: "mute",
        icon: muted ? MicOff : Mic,
        label: muted ? "Unmute" : "Mute",
        priority: 3,
        variant: "secondary",
        onSelect: onMute,
      },
      {
        id: "silence",
        icon: SilenceIcon,
        label: silenceLabel,
        priority: 2,
        render: () => (
          <IconButton label={silenceLabel} onClick={onSilence}>
            <SilenceIcon />
          </IconButton>
        ),
        onSelect: onSilence,
      },
    );

  return (
    <ActionBar
      label="Call controls"
      size="sm"
      width="content"
      items={items}
      end={
        <Button size="sm" variant="danger" icon={PhoneOff} onClick={onEnd}>
          End call
        </Button>
      }
    />
  );
}
