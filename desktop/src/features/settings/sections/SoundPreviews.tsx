import { useEffect, useRef, useState } from "react";
import { Play, Square } from "lucide-react";
import { IconButton, SettingsRow, Switch, notify } from "@misty-ui/desktop";
import { useMessageNotices } from "@/shared/lib/messageNotices";
import { useSoundPreferences } from "@/shared/lib/soundPreferences";
import { DesktopSettingsSection } from "@/features/settings/components/DesktopSettingsUI";
import { resolveSetting } from "@/features/settings/device-preferences/settingResolution";
import { useDevicePreferences } from "@/features/settings/device-preferences/store";
import {
  soundPreviewPort,
  soundPreviews,
  type PreviewSound,
} from "@/features/settings/soundPreviews";

export function SoundPreviews() {
  const messageSound = useMessageNotices((state) => state.value.sound);
  const sounds = useSoundPreferences((state) => state.value);
  const agentSounds = useDevicePreferences(({ state }) =>
    state ? Boolean(resolveSetting(state, "agents.run_sounds").value) : true,
  );
  const current = useRef<AbortController | null>(null);
  const [playing, setPlaying] = useState<PreviewSound | null>(null);
  const [playingAll, setPlayingAll] = useState(false);

  useEffect(() => () => current.current?.abort(), []);

  function setEnabled(id: PreviewSound, enabled: boolean) {
    if (id === "message") {
      useMessageNotices.getState().set((value) => ({ ...value, sound: enabled }));
    } else {
      useSoundPreferences.getState().set((value) => ({ ...value, [id]: enabled }));
    }
  }

  function stop() {
    current.current?.abort();
    current.current = null;
    setPlaying(null);
    setPlayingAll(false);
  }

  async function play(one?: PreviewSound) {
    stop();
    const controller = new AbortController();
    current.current = controller;
    const { signal } = controller;
    setPlayingAll(!one);
    try {
      const queue = one ? [one] : soundPreviews.map(({ id }) => id);
      for (const sound of queue) {
        if (signal.aborted) return;
        setPlaying(sound);
        await soundPreviewPort.get()(sound, signal);
        if (signal.aborted) return;
        setPlaying(null);
        if (sound !== queue.at(-1)) await new Promise((resolve) => setTimeout(resolve, 300));
      }
    } catch {
      if (!signal.aborted) notify({ message: "Couldn’t play the sound preview", tone: "error" });
    } finally {
      if (!signal.aborted) stop();
    }
  }

  return (
    <DesktopSettingsSection
      title="Sound previews"
      description={agentSounds ? undefined : "Agent sounds are off in Agent alerts above."}
      section="notifications-sounds"
      data-settings-target="Sound previews"
      tabIndex={-1}
      action={{
        label: playingAll ? "Stop all" : "Play all",
        onSelect: playingAll ? stop : () => void play(),
      }}
    >
      {soundPreviews.map(({ id, label }) => {
        const active = playing === id;
        const disabled = !agentSounds && (id === "agentFinished" || id === "agentNeedsInput");
        return (
          <SettingsRow key={id} compact label={label}>
            <IconButton
              label={`${active ? "Stop" : "Play"} ${label.toLowerCase()} sound`}
              onClick={active ? stop : () => void play(id)}
            >
              {active ? <Square /> : <Play />}
            </IconButton>
            <Switch
              aria-label={id === "message" ? "Message sound" : `${label} sound`}
              checked={id === "message" ? messageSound : sounds[id]}
              disabled={disabled}
              onCheckedChange={(enabled) => setEnabled(id, enabled)}
            />
          </SettingsRow>
        );
      })}
    </DesktopSettingsSection>
  );
}
