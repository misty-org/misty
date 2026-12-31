import { Button, OptionSelect, Slider } from "@misty-ui/desktop";
import { useEffect, useState } from "react";
import {
  AMBIENT_TRACKS,
  ambientMusic,
  type AmbientMusicState,
  type AmbientTrackId,
} from "@/features/app-windows/core";
import { DesktopSettingsRow } from "@/features/settings";

export function AmbientMusicSettings() {
  const [music, setMusic] = useState<AmbientMusicState>(() => ambientMusic.getState());

  useEffect(() => ambientMusic.subscribe(setMusic), []);

  return (
    <DesktopSettingsRow
      label="Background music"
      description="Optional synthesized focus soundscape that plays softly while you work."
    >
      <div className="flex items-center gap-2">
        <OptionSelect
          aria-label="Background music track"
          value={music.track}
          className="w-40"
          options={AMBIENT_TRACKS.map((t) => ({ value: t.id, label: t.label }))}
          onValueChange={(next) => ambientMusic.play(next as AmbientTrackId)}
        />
        <Button size="sm" variant="secondary" onClick={() => ambientMusic.toggle()}>
          {music.playing ? "Pause" : "Play"}
        </Button>
        <Slider
          aria-label="Background music volume"
          className="w-20"
          min={0}
          max={100}
          value={[music.volume]}
          onValueChange={([volume]) => ambientMusic.setVolume(volume!)}
        />
      </div>
    </DesktopSettingsRow>
  );
}
