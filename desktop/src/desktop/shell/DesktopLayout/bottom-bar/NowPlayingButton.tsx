import { X } from "lucide-react";
import { useEffect, useMemo } from "react";
import {
  AudioLinesIcon,
  IconButton,
  MediaPlayerCard,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
} from "@misty-ui/desktop";
import type { WorkspaceView } from "@/features/app-windows";
import {
  actOnPageMedia,
  closePageMedia,
  followPageMedia,
  setPageMuted,
  SiteIcon,
  usePageMedia,
} from "@/features/browser";
import {
  usePlayingSources,
  type PlayingSource,
} from "@/desktop/shell/DesktopLayout/panes/pageMediaViews";
import { WorkspaceTabIcon } from "@/desktop/shell/DesktopLayout/panes/WorkspaceTabIcon";

const MOST_SHOWN = 3;

function useShownSources() {
  useEffect(() => followPageMedia(), []);
  const sources = usePlayingSources();
  const closed = usePageMedia((state) => state.closed);
  const shown = useMemo(
    () =>
      sources
        .filter((source) => !closed[source.page.key])
        .sort(
          (a, b) =>
            Number(b.page.media.playing) - Number(a.page.media.playing) ||
            b.page.startedAt - a.page.startedAt,
        )
        .slice(0, MOST_SHOWN),
    [sources, closed],
  );
  return shown;
}

/** Current playing audio/media popover trigger. */
export function NowPlayingButton(props: {
  onOpen(view: WorkspaceView): void;
  side?: "left" | "right" | "top" | "bottom";
}) {
  const shown = useShownSources();
  const mutedMap = usePageMedia((state) => state.muted);
  const hasSources = shown.length > 0;
  const allMuted = hasSources && shown.every((source) => Boolean(mutedMap[source.page.key]));
  const isPlaying = hasSources && !allMuted && shown.some((source) => source.page.media.playing);
  const isOff = !hasSources || allMuted;
  const label = !hasSources ? "Nothing playing" : allMuted ? "Now playing (muted)" : "Now playing";
  const side = props.side ?? "bottom";

  return (
    <Popover>
      <PopoverTrigger asChild>
        <IconButton
          label={label}
          tooltipSide={side === "left" || side === "right" ? side : undefined}
        >
          <AudioLinesIcon animated={isPlaying} off={isOff} />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent side={side} align="end" size="md" aria-label="Now playing">
        {hasSources ? (
          <div className="flex flex-col gap-2">
            {shown.map((source) => (
              <PopupPlayer key={source.page.key} source={source} onOpen={props.onOpen} />
            ))}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5 text-center">
            <Text size="meta" weight="medium" tone="bright">
              Nothing playing
            </Text>
            <Text size="caption" tone="muted" wrap>
              Audio from Browser tabs will appear here.
            </Text>
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}

function PopupPlayer({
  source,
  onOpen,
}: {
  source: PlayingSource;
  onOpen(view: WorkspaceView): void;
}) {
  const muted = usePageMedia((state) => Boolean(state.muted[source.page.key]));
  return (
    <section aria-label={source.page.media.title || source.name}>
      <PlayerCard source={source} onOpen={onOpen} muted={muted} />
    </section>
  );
}

function PlayerCard({
  source,
  onOpen,
  muted,
}: {
  source: PlayingSource;
  onOpen(view: WorkspaceView): void;
  muted: boolean;
}) {
  const { page, view, name, show } = source;
  const { media } = page;
  const title = media.title || name;
  return (
    <MediaPlayerCard
      title={title}
      detail={media.artist || (media.title ? name : undefined)}
      artwork={media.artwork || undefined}
      playing={media.playing}
      position={media.position}
      length={media.duration}
      muted={muted}
      canPrevious={media.canPrevious}
      canNext={media.canNext}
      onPlay={() => actOnPageMedia(page, "play")}
      onPause={() => actOnPageMedia(page, "pause")}
      onPrevious={() => actOnPageMedia(page, "previoustrack")}
      onNext={() => actOnPageMedia(page, "nexttrack")}
      onSeek={media.canSeek ? (seconds) => actOnPageMedia(page, "seekto", seconds) : undefined}
      onToggleMute={() => setPageMuted(page, !muted)}
      source={
        view || show ? (
          <IconButton
            label={`Show ${name || title}`}
            onClick={() => {
              if (show) show(onOpen);
              else if (view) onOpen(view);
            }}
          >
            {source.site ? (
              <SiteIcon
                url={source.site.url}
                icon={source.site.icon}
                className="size-4 shrink-0 rounded-xs"
              />
            ) : (
              <WorkspaceTabIcon view={view} />
            )}
          </IconButton>
        ) : null
      }
      actions={
        <IconButton size="sm" label="Close player" onClick={() => closePageMedia(page)}>
          <X aria-hidden="true" />
        </IconButton>
      }
    />
  );
}
