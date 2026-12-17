import { useMemo, type ReactNode } from "react";
import { shortAgo } from "@/features/agents";
import { ShortcutText } from "@/features/shortcuts";
import {
  MessageContextPreview,
  TaskPreview,
  useArtifactThumbs,
  type Artifact,
} from "@/features/spaces";
import { markSlotClass } from "@/desktop/shell/DesktopLayout/styles";
import { markParts, type Part } from "@/features/search";
import { useNow } from "@/shared/hooks/use_now";
import {
  CommandPaletteDestinations,
  CommandPaletteFoot,
  CommandPaletteGroup,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPaletteMatch,
  CommandPalettePreviewHeader,
  CommandPalettePreviewMedia,
  CommandPalettePreviewQuote,
  CommandPaletteSplit,
  cn,
  Kbd,
  OverflowFadeText,
  PaneLoading,
  PropertyList,
  Text,
} from "@misty/ui";
import { useSearchUses } from "./search_store";
import type { SearchHit } from "./search_types";
import type { SearchPlace } from "./search_places";
function Hint(props: { className?: string; children: ReactNode }) {
  return (
    <Text bare tone="muted" className={props.className}>
      {props.children}
    </Text>
  );
}

function Keys({ label, keys }: { label: string; keys: string[] }) {
  return (
    <Hint>
      {label}
      {keys.map((key, index) => (
        <Kbd key={key} size="micro" className={index ? "ml-0.5" : "ml-1"}>
          {key}
        </Kbd>
      ))}
    </Hint>
  );
}

export interface HitAction {
  id: string;
  label: string;
  mark: ReactNode;
  keys?: string[];
  run(): void | Promise<void>;
}

function Preview({ hit, text }: { hit: SearchHit; text: string }) {
  const preview = hit.preview;
  if (preview?.message)
    return (
      <MessageContextPreview spaceId={preview.message.spaceId} messageId={preview.message.id} />
    );
  if (preview?.task) return <TaskPreview spaceId={preview.task.spaceId} taskId={preview.task.id} />;
  if (preview?.artifact)
    return <ArtifactPreview hit={hit} text={text} artifact={preview.artifact} />;
  return <PreviewDetails hit={hit} text={text} />;
}

function ArtifactPreview({
  hit,
  text,
  artifact,
}: {
  hit: SearchHit;
  text: string;
  artifact: Artifact;
}) {
  const shown = useMemo(() => [artifact], [artifact]);
  const picture = useArtifactThumbs(shown)[artifact.id];
  if (picture)
    return (
      <CommandPalettePreviewMedia>
        <img src={picture} alt={artifact.name} draggable={false} />
      </CommandPalettePreviewMedia>
    );
  return <PreviewDetails hit={hit} text={text} />;
}

function PreviewDetails({ hit, text }: { hit: SearchHit; text: string }) {
  const preview = hit.preview;
  const quote = preview?.quote ?? hit.excerpt;
  const facts = (preview?.facts ?? []).filter((fact) => fact.value);
  return (
    <>
      <CommandPalettePreviewHeader
        mark={hit.icon}
        title={text ? <Marked parts={markParts(hit.title, text)} /> : hit.title}
      />
      {quote?.length ? (
        <CommandPalettePreviewQuote>
          <Marked parts={quote} />
        </CommandPalettePreviewQuote>
      ) : null}
      {facts.length ? (
        <PropertyList
          layout="info"
          items={facts.map((fact) => ({ label: fact.label, value: fact.value }))}
        />
      ) : null}
    </>
  );
}

function Marked({ parts }: { parts: Part[] }) {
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

export function SearchResults({
  previewed,
  text,
  acting,
  actions,
  doAction,
  empty,
  typed,
  launching,
  places,
  groups,
  running,
  run,
  waiting,
  close,
}: {
  previewed?: SearchHit;
  text: string;
  acting: boolean;
  actions: HitAction[];
  doAction(action: HitAction): void;
  empty: boolean;
  typed: boolean;
  launching: boolean;
  places: SearchPlace[];
  groups: [string, SearchHit[]][];
  running: string;
  run(hit: SearchHit): void;
  waiting: boolean;
  close(): void;
}) {
  const now = useNow();
  return (
    <CommandPaletteSplit
      preview={previewed ? <Preview hit={previewed} text={acting ? "" : text} /> : undefined}
    >
      <CommandPaletteList className="min-h-0 px-2 pt-1.5 pb-2">
        {acting ? (
          <CommandPaletteGroup>
            {actions.map((action) => (
              <CommandPaletteItem
                key={action.id}
                value={`action-${action.id}`}
                onSelect={() => void doAction(action)}
              >
                <Text bare tone="muted" className={markSlotClass}>
                  {action.mark}
                </Text>
                <OverflowFadeText className="min-w-0 flex-1">{action.label}</OverflowFadeText>
                {action.keys ? (
                  <Text bare tone="muted" className="flex flex-none gap-0.5">
                    {action.keys.map((key) => (
                      <Kbd key={key} size="micro">
                        {key}
                      </Kbd>
                    ))}
                  </Text>
                ) : null}
              </CommandPaletteItem>
            ))}
          </CommandPaletteGroup>
        ) : null}
        {acting ? null : empty ? (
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
        {launching && !acting ? (
          <CommandPaletteGroup forceMount aria-label="Apps" className="mb-1.5">
            <Text
              as="div"
              bare
              size="caption"
              tone="muted"
              className="px-2.5 pt-1 pb-1 font-medium"
            >
              Jump to
            </Text>
            <CommandPaletteDestinations
              items={places}
              onSelect={(id) => {
                const place = places.find((place) => place.id === id);
                if (!place) return;
                useSearchUses.getState().note("place:" + id);
                close();
                place.open();
              }}
            />
          </CommandPaletteGroup>
        ) : null}
        {acting
          ? null
          : groups.map(([heading, list]) => (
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
                    className={cn("misty-search-item", running === hit.id && "opacity-60")}
                    twoLines={Boolean(hit.excerpt?.length)}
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
                        <ShortcutText
                          commandId={hit.shortcutId}
                          className="flex-none text-caption"
                        />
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
        {waiting && !acting ? <PaneLoading label="Searching" inline /> : null}
      </CommandPaletteList>
    </CommandPaletteSplit>
  );
}
export function SearchKeys({
  acting,
  splitting,
  current,
}: {
  acting: boolean;
  splitting: boolean;
  current?: SearchHit;
}) {
  return (
    <>
      {acting ? (
        <CommandPaletteFoot end={<Keys label="Back" keys={["esc"]} />}>
          {splitting ? (
            <Keys label="Split" keys={["←", "→", "↑", "↓"]} />
          ) : (
            <Keys label="Run" keys={["↵"]} />
          )}
        </CommandPaletteFoot>
      ) : current ? (
        <CommandPaletteFoot end={<Keys label="Actions" keys={["⇥"]} />}>
          <Keys label="Navigate" keys={["↑", "↓"]} />
          <Keys label="Open" keys={["↵"]} />
          {current.openIn ? (
            <>
              <Keys label="New tab" keys={["⌘", "↵"]} />
              <Keys label="Split" keys={["⌥", "↵"]} />
            </>
          ) : null}
        </CommandPaletteFoot>
      ) : (
        <CommandPaletteFoot end={<Keys label="Close" keys={["esc"]} />}>
          <Keys label="Navigate" keys={["↑", "↓"]} />
          <Keys label="Open" keys={["↵"]} />
        </CommandPaletteFoot>
      )}
    </>
  );
}
