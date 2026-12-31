import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Download, FileText, Pause, Play } from "lucide-react";
import {
  Button,
  IconButton,
  PaneLoading,
  Pressable,
  SpoilerOverlay,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { MessageAttachment } from "@/features/spaces/api/dto/entities";

const PLAYBACK_RATES = [1, 1.5, 2] as const;

export function formatVoiceDuration(ms: number): string {
  const totalSec = Math.max(0, Math.round(ms / 1000));
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

export function VoiceMessagePlayer({
  attachment,
  url,
  loading,
  error,
  onDownload,
  onRetry,
  actions,
}: {
  attachment: MessageAttachment;
  url?: string;
  loading: boolean;
  error?: string;
  onDownload: () => void;
  onRetry: () => void;
  actions?: ReactNode;
}) {
  const audioRef = useRef<HTMLAudioElement>(null);
  const [playing, setPlaying] = useState(false);
  const [currentSec, setCurrentSec] = useState(0);
  const [durationSec, setDurationSec] = useState(() =>
    attachment.duration_ms ? attachment.duration_ms / 1000 : 0,
  );
  const [rateIndex, setRateIndex] = useState(0);
  const [showTranscript, setShowTranscript] = useState(true);

  const bars = useMemo(() => {
    if (attachment.waveform && attachment.waveform.length > 0) {
      return attachment.waveform.slice(0, 48).map((v) => Math.max(12, Math.min(100, v)));
    }
    return Array.from({ length: 32 }, (_, idx) => 24 + ((idx * 19) % 52));
  }, [attachment.waveform]);

  const rate = PLAYBACK_RATES[rateIndex] ?? 1;

  useEffect(() => {
    if (audioRef.current) {
      audioRef.current.playbackRate = rate;
    }
  }, [rate]);

  const togglePlay = () => {
    const audio = audioRef.current;
    if (!audio || !url) return;
    if (audio.paused) {
      void audio.play().catch(() => setPlaying(false));
    } else {
      audio.pause();
    }
  };

  const seekToRatio = (ratio: number) => {
    const audio = audioRef.current;
    const total = durationSec || audio?.duration || 0;
    if (!audio || !Number.isFinite(total) || total <= 0) return;
    const next = Math.max(0, Math.min(total, total * ratio));
    audio.currentTime = next;
    setCurrentSec(next);
  };

  const progress = durationSec > 0 ? Math.min(1, currentSec / durationSec) : 0;

  const card = (
    <Surface
      tone="card"
      radius="md"
      className="flex w-full max-w-md flex-col gap-2 border border-edge-faint p-3"
    >
      {url ? (
        <audio
          ref={audioRef}
          src={url}
          preload="metadata"
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => {
            setPlaying(false);
            setCurrentSec(0);
          }}
          onLoadedMetadata={(event) => {
            const d = event.currentTarget.duration;
            if (Number.isFinite(d) && d > 0) setDurationSec(d);
          }}
          onTimeUpdate={(event) => setCurrentSec(event.currentTarget.currentTime)}
        />
      ) : null}

      <div className="flex items-center gap-2.5">
        <IconButton
          label={playing ? "Pause voice message" : "Play voice message"}
          disabled={!url || loading}
          onClick={togglePlay}
        >
          {playing ? <Pause /> : <Play />}
        </IconButton>

        <div className="flex min-w-0 flex-1 flex-col gap-1">
          {loading ? (
            <PaneLoading label="Loading voice message" inline />
          ) : error ? (
            <div className="flex items-center gap-2">
              <Text size="caption" tone="failed">
                Could not load audio
              </Text>
              <Button type="button" variant="quiet" onClick={onRetry}>
                Retry
              </Button>
            </div>
          ) : (
            <div
              className="flex h-8 items-center gap-0.5"
              role="group"
              aria-label="Voice message waveform"
            >
              {bars.map((height, idx) => {
                const ratio = (idx + 0.5) / bars.length;
                const filled = ratio <= progress;
                return (
                  <Pressable
                    key={idx}
                    type="button"
                    aria-label={`Jump to ${Math.round(ratio * 100)}%`}
                    onClick={() => seekToRatio(idx / bars.length)}
                    className="flex h-full flex-1 items-center justify-center"
                  >
                    <span
                      aria-hidden="true"
                      className={
                        filled
                          ? "block w-full rounded-full bg-control-active"
                          : "block w-full rounded-full bg-row-hover"
                      }
                      style={{ height: `${Math.max(18, height)}%` }}
                    />
                  </Pressable>
                );
              })}
            </div>
          )}
          <div className="flex items-center justify-between gap-2">
            <Text size="caption" tone="muted" className="tabular-nums">
              {playing || currentSec > 0
                ? `${formatVoiceDuration(currentSec * 1000)} / ${formatVoiceDuration(durationSec * 1000)}`
                : formatVoiceDuration((durationSec || (attachment.duration_ms ?? 0) / 1000) * 1000)}
            </Text>
            <div className="flex items-center gap-1">
              <Button
                type="button"
                variant="quiet"
                onClick={() => setRateIndex((i) => (i + 1) % PLAYBACK_RATES.length)}
              >
                {`${rate}x`}
              </Button>
              {attachment.transcript ? (
                <IconButton
                  label={showTranscript ? "Hide transcript" : "Show transcript"}
                  aria-pressed={showTranscript}
                  onClick={() => setShowTranscript((v) => !v)}
                >
                  <FileText />
                </IconButton>
              ) : null}
              <IconButton label="Download voice message" onClick={onDownload}>
                <Download />
              </IconButton>
              {actions}
            </div>
          </div>
        </div>
      </div>

      {attachment.transcript && showTranscript ? (
        <Surface tone="page" radius="sm" className="px-2.5 py-1.5">
          <Text size="meta" tone="default" wrap>
            {attachment.transcript}
          </Text>
        </Surface>
      ) : null}
    </Surface>
  );

  if (attachment.spoiler) {
    return (
      <SpoilerOverlay active label="Voice message spoiler">
        {card}
      </SpoilerOverlay>
    );
  }
  return card;
}
