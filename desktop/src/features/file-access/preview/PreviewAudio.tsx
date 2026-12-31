import { Music } from "lucide-react";
import { useRef, useState } from "react";
import { MediaPlayerCard, Surface } from "@misty-ui/desktop";

export function PreviewAudio({
  url,
  name,
  startAt,
}: {
  url: string;
  name: string;
  startAt?: number;
}) {
  const audio = useRef<HTMLAudioElement>(null);
  const [playing, setPlaying] = useState(false);
  const [position, setPosition] = useState(0);
  const [length, setLength] = useState<number | null>(null);
  const [muted, setMuted] = useState(false);
  const [failed, setFailed] = useState(false);
  return (
    <div className="grid h-full w-full place-items-center p-4">
      <Surface tone="card" edge="hairline" radius="xl" className="w-full max-w-md">
        <MediaPlayerCard
          title={name}
          detail={failed ? "This file couldn't be played." : undefined}
          source={<Music aria-hidden="true" />}
          playing={playing}
          position={position}
          length={length}
          muted={muted}
          // A file that can't be played reports it through onError.
          onPlay={() => void audio.current?.play().catch(() => setPlaying(false))}
          onPause={() => audio.current?.pause()}
          onSeek={(seconds) => {
            if (audio.current) audio.current.currentTime = seconds;
            setPosition(seconds);
          }}
          onToggleMute={() => setMuted((now) => !now)}
        />
        <audio
          ref={audio}
          src={url}
          muted={muted}
          preload="metadata"
          onLoadedMetadata={(event) => {
            const player = event.currentTarget;
            if (startAt) player.currentTime = startAt;
            setPosition(player.currentTime);
            setLength(Number.isFinite(player.duration) ? player.duration : null);
          }}
          onDurationChange={(event) => {
            const { duration } = event.currentTarget;
            setLength(Number.isFinite(duration) ? duration : null);
          }}
          onTimeUpdate={(event) => setPosition(event.currentTarget.currentTime)}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => setPlaying(false)}
          onError={() => {
            setPlaying(false);
            setFailed(true);
          }}
        />
      </Surface>
    </div>
  );
}
