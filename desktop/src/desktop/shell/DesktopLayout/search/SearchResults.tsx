import { useMemo, type ReactNode } from "react";
import { Marked, SearchGroups } from "@/features/search/SearchGroups";
import { ShortcutText } from "@/features/shortcuts";
import {
  MessageContextPreview,
  TaskPreview,
  useArtifactThumbs,
  type Artifact,
} from "@/features/spaces";
import { markSlotClass } from "@/desktop/shell/DesktopLayout/styles";
import { markParts } from "@/features/search";
import {
  CommandPaletteFoot,
  CommandPaletteGroup,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPalettePreviewHeader,
  CommandPalettePreviewMedia,
  CommandPalettePreviewQuote,
  CommandPaletteSplit,
  Kbd,
  OverflowFadeText,
  PropertyList,
  Text,
} from "@misty/ui";
import type { SearchHit, SearchHitAction } from "./search_types";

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

export type HitAction = SearchHitAction;

export function hasRichPreview(hit: SearchHit | undefined): boolean {
  if (!hit) return false;
  const preview = hit.preview;
  if (!preview) return Boolean(hit.excerpt?.length);
  if (preview.message || preview.task || preview.artifact) return true;
  if (preview.quote?.length) return true;
  return Boolean(preview.facts?.some((fact) => fact.value));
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

export function SearchResults({
  previewed,
  text,
  acting,
  actions,
  doAction,
  empty,
  typed,
  groups,
  running,
  run,
  waiting,
}: {
  previewed?: SearchHit;
  text: string;
  acting: boolean;
  actions: HitAction[];
  doAction(action: HitAction): void;
  empty: boolean;
  typed: boolean;
  groups: [string, SearchHit[]][];
  running: string;
  run(hit: SearchHit): void;
  waiting: boolean;
}) {
  const showPreview = hasRichPreview(previewed);
  return (
    <CommandPaletteSplit
      preview={
        showPreview && previewed ? (
          <Preview hit={previewed} text={acting ? "" : text} />
        ) : undefined
      }
    >
      <CommandPaletteList className="min-h-0 px-1.5 pt-1.5 pb-2">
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
        {!acting && (
          <SearchGroups
            text={text}
            typed={typed}
            empty={empty}
            running={running}
            waiting={waiting}
            groups={groups}
            run={run}
            shortcut={(commandId) => (
              <ShortcutText commandId={commandId} className="flex-none text-caption" />
            )}
          />
        )}
      </CommandPaletteList>
    </CommandPaletteSplit>
  );
}

export function SearchKeys({
  acting,
  drilldown,
  splitting,
  current,
}: {
  acting: boolean;
  drilldown: boolean;
  splitting: boolean;
  current?: SearchHit;
}) {
  if (acting) {
    return (
      <CommandPaletteFoot end={<Keys label="Back" keys={["esc"]} />}>
        {splitting ? (
          <Keys label="Split" keys={["←", "→", "↑", "↓"]} />
        ) : (
          <Keys label="Run" keys={["↵"]} />
        )}
      </CommandPaletteFoot>
    );
  }
  if (drilldown) {
    return (
      <CommandPaletteFoot end={<Keys label="Back" keys={["esc"]} />}>
        <Keys label="Navigate" keys={["↑", "↓"]} />
        <Keys label="Select" keys={["↵"]} />
      </CommandPaletteFoot>
    );
  }
  if (current) {
    return (
      <CommandPaletteFoot
        end={
          <>
            <Keys label="Filter" keys={["⇧", "⇥"]} />
            <Keys label="Actions" keys={["⇥"]} />
          </>
        }
      >
        <Keys label="Navigate" keys={["↑", "↓"]} />
        <Keys label={current.drilldown ? "Choose" : "Open"} keys={["↵"]} />
        {current.openIn ? <Keys label="Split" keys={["⌥", "↵"]} /> : null}
      </CommandPaletteFoot>
    );
  }
  return (
    <CommandPaletteFoot end={<Keys label="Close" keys={["esc"]} />}>
      <Keys label="Navigate" keys={["↑", "↓"]} />
      <Keys label="Filter" keys={["⇧", "⇥"]} />
    </CommandPaletteFoot>
  );
}
