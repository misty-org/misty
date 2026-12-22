import { X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  AudioLinesIcon,
  IconButton,
  MediaPlayerCard,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Surface,
  Text,
} from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import {
  actOnPageMedia,
  closePageMedia,
  followPageMedia,
  setPageMuted,
  SiteIcon,
  usePageMedia,
} from "@/features/browser";
import { usePlayingSources, type PlayingSource } from "./page_media_views";
import { WorkspaceTabIcon } from "./WorkspaceTabIcon";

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

/** Current playing audio/media popover trigger in the window top bar. */
export function NowPlayingButton(props: { onOpen(view: WorkspaceView): void }) {
  const shown = useShownSources();
  const mutedMap = usePageMedia((state) => state.muted);
  const hasSources = shown.length > 0;
  const allMuted = hasSources && shown.every((source) => Boolean(mutedMap[source.page.key]));
  const isPlaying = hasSources && !allMuted && shown.some((source) => source.page.media.playing);
  const isOff = !hasSources || allMuted;
  const label = !hasSources ? "Nothing playing" : allMuted ? "Now playing (muted)" : "Now playing";

  return (
    <Popover>
      <PopoverTrigger asChild>
        <IconButton label={label}>
          <AudioLinesIcon animated={isPlaying} off={isOff} />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent side="bottom" align="end" size="md" aria-label="Now playing">
        {hasSources ? (
          <div className="flex flex-col gap-2">
            {shown.map((source) => (
              <PopupPlayer key={source.page.key} source={source} onOpen={props.onOpen} />
            ))}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5 px-1 py-1.5 text-center">
            <Text size="meta" weight="medium" tone="bright">
              Nothing playing
            </Text>
            <Text size="caption" tone="muted">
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
  return <PlayerCard source={source} onOpen={onOpen} muted={muted} open />;
}

export function SidebarNowPlaying(props: { onOpen(view: WorkspaceView): void }) {
  const shown = useShownSources();
  if (!shown.length) return null;
  return (
    <div className="flex flex-col gap-2" aria-label="Now playing" role="group">
      {shown.map((source) => (
        <NowPlaying key={source.page.key} source={source} onOpen={props.onOpen} />
      ))}
    </div>
  );
}

function NowPlaying({
  source,
  onOpen,
}: {
  source: PlayingSource;
  onOpen(view: WorkspaceView): void;
}) {
  const { page, name } = source;
  const muted = usePageMedia((state) => Boolean(state.muted[page.key]));
  const [open, setOpen] = useState(false);
  return (
    <Surface
      as="section"
      tone="card"
      edge="hairline"
      radius="xl"
      className="shadow-sm"
      aria-label={page.media.title || name}
      data-misty-window-drag-block="true"
      onPointerEnter={() => setOpen(true)}
      onPointerLeave={() => setOpen(false)}
      onFocus={() => setOpen(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setOpen(false);
      }}
    >
      <PlayerCard source={source} onOpen={onOpen} muted={muted} open={open} />
    </Surface>
  );
}

function PlayerCard({
  source,
  onOpen,
  muted,
  open,
}: {
  source: PlayingSource;
  onOpen(view: WorkspaceView): void;
  muted: boolean;
  open: boolean;
}) {
  const { page, view, name, focus } = source;
  const { media } = page;
  const title = media.title || name;
  return (
    <MediaPlayerCard
      compact={!open}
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
          view ? (
            <IconButton
              label={`Show ${name || title}`}
              onClick={() => {
                focus?.();
                onOpen(view);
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
