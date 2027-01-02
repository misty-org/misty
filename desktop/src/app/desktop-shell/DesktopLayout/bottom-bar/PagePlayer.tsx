import { X } from "lucide-react";
import { IconButton, MediaPlayerCard } from "@misty-ui/desktop";
import type { WorkspaceView } from "@app/windows";
import {
  actOnPageMedia,
  closePageMedia,
  setPageMuted,
  SiteIcon,
  usePageMedia,
} from "@features/browser";
import type { PlayingSource } from "@shell/panes/pageMediaViews";
import { WorkspaceTabIcon } from "@shell/panes/WorkspaceTabIcon";

/** One page's player in the "Now playing" popover. */
export function PagePlayer({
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
