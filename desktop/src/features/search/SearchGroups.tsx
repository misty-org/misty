import type { ReactNode } from "react";
import { Check, ChevronRight } from "lucide-react";
import { shortAgo } from "@/features/agents";
import { markSlotClass } from "@/shared/lib/mark_slot";
import { markParts, type Part } from "@misty/work/search/search_rank";
import type { SearchHit } from "./search_types";
import {
  useNow,
  CommandPaletteGroup,
  CommandPaletteItem,
  CommandPaletteMatch,
  IndicatorDot,
  cn,
  OverflowFadeText,
  PaneLoading,
  Text,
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
  shortcut,
}: {
  text: string;
  typed: boolean;
  empty: boolean;
  running?: string;
  waiting: boolean;
  groups: [string, SearchHit[]][];
  run(hit: SearchHit): void;
  shortcut?(id: string): ReactNode;
}) {
  const now = useNow();
  return (
    <>
      {empty ? (
        <Text
          wrap
          as="div"
          size="meta"
          tone="muted"
          className="px-3 py-8 text-center leading-(--text-body--line-height)"
        >
          {typed ? `Nothing matches “${text}”` : "Nothing here yet"}
        </Text>
      ) : null}
      {groups.map(([heading, list]) => (
        <CommandPaletteGroup key={heading} className="mb-1">
          <Text
            as="div"
            bare
            size="caption"
            tone="muted"
            className="px-2 pt-1.5 pb-1 font-medium"
          >
            {heading}
          </Text>
          {list.map((hit) => (
            <CommandPaletteItem
              key={hit.id}
              value={hit.id}
              className={cn("misty-search-item", running === hit.id && "opacity-60")}
              twoLines={Boolean(hit.excerpt?.length)}
              data-running={running === hit.id ? "true" : undefined}
              onSelect={() => void run(hit)}
            >
              <span className={cn("relative", markSlotClass)}>
                <Text
                  bare
                  tone="muted"
                  className="flex items-center justify-center [&>span]:text-control [&>span]:leading-none"
                >
                  {hit.icon}
                </Text>
                {hit.dot ? <IndicatorDot state={hit.dot} /> : null}
              </span>
              <span className="flex min-w-0 flex-1 flex-col">
                <OverflowFadeText className="misty-search-title">
                  {typed ? <Marked parts={markParts(hit.title, text)} /> : hit.title}
                </OverflowFadeText>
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
              {hit.checked ? (
                <Text bare tone="bright" className="flex flex-none items-center">
                  <Check aria-label="Current" />
                </Text>
              ) : hit.shortcutId ? (
                <Text bare tone="muted" className="contents">
                  {shortcut?.(hit.shortcutId)}
                </Text>
              ) : hit.drilldown ? (
                <Text bare tone="muted" className="flex flex-none items-center gap-1.5">
                  {hit.detail ? (
                    <Text size="caption" tone="muted" className="min-w-0">
                      {hit.detail}
                    </Text>
                  ) : null}
                  <ChevronRight aria-hidden />
                </Text>
              ) : hit.detail || hit.updatedAt ? (
                <span className="flex max-w-2/5 min-w-0 items-center gap-2">
                  {hit.detail ? (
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
