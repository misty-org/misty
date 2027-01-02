import { lazy, Suspense, useEffect, useMemo } from "react";
import {
  AudioLinesIcon,
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
} from "@misty-ui/desktop";
import type { WorkspaceView } from "@app/windows";
import { followPageMedia, usePageMedia } from "@features/browser";
import { usePlayingSources } from "@shell/panes/pageMediaViews";

const PagePlayer = lazy(() =>
  import("./PagePlayer").then((module) => ({ default: module.PagePlayer })),
);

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
            <Suspense fallback={null}>
              {shown.map((source) => (
                <PagePlayer key={source.page.key} source={source} onOpen={props.onOpen} />
              ))}
            </Suspense>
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
