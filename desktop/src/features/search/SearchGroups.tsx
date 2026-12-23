import type { ReactNode } from "react";
import { shortAgo } from "@/features/agents";
import { markSlotClass } from "@/shared/lib/mark_slot";
import { markParts, type Part } from "@misty/work/search/search_rank";
import type { SearchHit } from "./search_types";
import {
  useNow,
  useTouch,
  CommandPaletteDestinations,
  CommandPaletteGroup,
  CommandPaletteItem,
  CommandPaletteMatch,
  cn,
  OverflowFadeText,
  PaneLoading,
  Text,
  type IconSource,
} from "@misty/ui";
export function Marked({ parts }: { parts: Part[] }) {
  return (
    <>
      {parts.map((part, index) =>
        part.marked ? (
          <CommandPaletteMatch key={index}>{part.text}</CommandPaletteMatch>
        ) : (
          <span key={index}>{part.text}</span>
        ),
      )}
    </>
  );
}

export function SearchGroups({
  text,
  typed,
  empty,
  running,
  waiting,
  groups,
  run,
  places,
  onJump,
  shortcut,
}: {
  text: string;
  typed: boolean;
  empty: boolean;
  running?: string;
  waiting: boolean;
  groups: [string, SearchHit[]][];
  run(hit: SearchHit): void;
  places?: readonly { id: string; label: string; icon: IconSource; open(): void }[];
  onJump?(id: string): void;
  shortcut?(id: string): ReactNode;
}) {
  const now = useNow();
  const touch = useTouch();
  return (
    <>
      {empty ? (
        <Text
          wrap
          as="div"
          size="meta"
          tone="muted"
          className="px-3 py-7 text-center leading-(--text-body--line-height)"
        >
          {typed ? `Nothing matches “${text}”` : "Nothing here yet"}
        </Text>
      ) : null}
      {places?.length ? (
        <CommandPaletteGroup forceMount aria-label="Apps" className="mb-1.5">
          <Text as="div" bare size="caption" tone="muted" className="px-2.5 pt-1 pb-1 font-medium">
            Jump to
          </Text>
          <CommandPaletteDestinations
            items={places}
            onSelect={(id) => {
              const place = places.find((place) => place.id === id);
              if (!place) return;
              onJump?.(id);
              place.open();
            }}
          />
        </CommandPaletteGroup>
      ) : null}
      {groups.map(([heading, list]) => (
        <CommandPaletteGroup key={heading} className="mb-1">
          <Text
            as="div"
            bare
            size="caption"
            tone="muted"
            className="px-2.5 pt-1.5 pb-1 font-medium"
          >
            {heading}
          </Text>
          {list.map((hit) => (
            <CommandPaletteItem
              key={hit.id}
              value={hit.id}
              aria-label={touch ? hit.title : undefined}
              className={cn(
                "misty-search-item",
                touch &&
                  "min-h-(--touch-row) gap-3 px-2 text-control active:bg-control-hover data-[selected=true]:bg-transparent",
                running === hit.id && "opacity-60",
              )}
              twoLines={Boolean(hit.excerpt?.length || (touch && hit.detail))}
              data-running={running === hit.id ? "true" : undefined}
              onSelect={() => void run(hit)}
            >
              <Text
                bare
                tone="muted"
                className={cn(markSlotClass, "[&>span]:text-control [&>span]:leading-none")}
              >
                {hit.icon}
              </Text>
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <OverflowFadeText className="misty-search-title">
                  {typed ? <Marked parts={markParts(hit.title, text)} /> : hit.title}
                </OverflowFadeText>
                {touch && hit.detail && !hit.excerpt?.length ? (
                  <Text size="caption" tone="muted" className="min-w-0">
                    {hit.detail}
                  </Text>
                ) : null}
                {hit.excerpt?.length ? (
                  <Text
                    size="caption"
                    tone="muted"
                    className="misty-search-excerpt leading-(--text-body--line-height)"
                  >
                    <Marked parts={hit.excerpt} />
                  </Text>
                ) : null}
              </span>
              {hit.shortcutId ? (
                <Text bare tone="muted" className="contents">
                  {shortcut?.(hit.shortcutId)}
                </Text>
              ) : (hit.detail && (!touch || hit.excerpt?.length)) || hit.updatedAt ? (
                <span className="flex max-w-2/5 min-w-0 items-center gap-2">
                  {hit.detail && (!touch || hit.excerpt?.length) ? (
                    <Text size="caption" tone="muted" className="min-w-0">
                      {hit.detail}
                    </Text>
                  ) : null}
                  {hit.updatedAt ? (
                    <Text size="caption" tone="muted" className="flex-none">
                      {shortAgo(hit.updatedAt, now)}
                    </Text>
                  ) : null}
                </span>
              ) : null}
            </CommandPaletteItem>
          ))}
        </CommandPaletteGroup>
      ))}
      {waiting ? <PaneLoading label="Searching" inline /> : null}
    </>
  );
}
