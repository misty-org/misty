import { useEffect, useMemo, useState } from "react";
import { X } from "lucide-react";
import { IconButton, ListRow, SectionHeading, Surface, Text } from "@misty/ui";
import {
  showFoundPlaces,
  useFoundPlaces,
  type FoundPlaces,
} from "@misty/work/project/code_places_store";
import type { CodePlace } from "@misty/work/project/lsp_replies";

/** More than this is hard to look through, and slow to draw. */
const MOST_ROWS = 500;

/** Where a definition or the uses of a name were found, under the code. */
export function CodePlacesList({
  viewKey,
  readText,
  onOpen,
}: {
  viewKey: string;
  /** A project file as the person has it now, for showing the lines that were found. */
  readText(relative: string): Promise<string | undefined>;
  onOpen(place: { relative: string; line: number; column: number }): void;
}) {
  const found = useFoundPlaces((state) => state.byView.get(viewKey));
  return found ? (
    <FoundPlacesList
      {...found}
      readText={readText}
      onOpen={({ relative, line, column }) => relative && onOpen({ relative, line, column })}
      onClose={() => showFoundPlaces(viewKey, undefined)}
    />
  ) : null;
}

function FoundPlacesList({
  title,
  places,
  readText,
  onOpen,
  onClose,
}: FoundPlaces & {
  readText(relative: string): Promise<string | undefined>;
  onOpen(place: CodePlace): void;
  onClose(): void;
}) {
  const [lines, setLines] = useState<ReadonlyMap<string, readonly string[]>>(new Map());
  const files = useMemo(() => {
    const found = new Map<string, CodePlace[]>();
    for (const place of places.slice(0, MOST_ROWS)) {
      const name = place.relative ?? "Outside this project";
      found.set(name, [...(found.get(name) ?? []), place]);
    }
    return [...found];
  }, [places]);

  useEffect(() => {
    let left = false;
    void (async () => {
      for (const [relative, [first]] of files) {
        if (!first?.relative) continue;
        const text = await readText(relative).catch(() => undefined);
        if (left) return;
        if (text !== undefined) setLines((old) => new Map(old).set(relative, text.split("\n")));
      }
    })();
    return () => {
      left = true;
    };
  }, [files, readText]);

  return (
    <Surface
      tone="card"
      edge="hairline"
      className="flex max-h-[40%] shrink-0 flex-col border-x-0 border-b-0"
      onKeyDown={(event) => {
        if (event.key === "Escape") onClose();
      }}
    >
      <div className="flex shrink-0 items-center justify-between gap-2 px-3 py-1.5">
        <Text size="meta" weight="medium" tone="bright">
          {places.length > MOST_ROWS
            ? `${title}, first ${MOST_ROWS} of ${places.length}`
            : `${title}, ${places.length}`}
        </Text>
        <IconButton label="Close list" onClick={onClose}>
          <X />
        </IconButton>
      </div>
      <div className="flex min-h-0 flex-col gap-2 overflow-y-auto px-2 pb-1.5">
        {files.map(([name, rows]) => (
          <div key={name} className="flex flex-col gap-0.5">
            <SectionHeading title={name} count={rows.length} />
            {rows.map((place) => (
              <ListRow
                key={`${place.uri}:${place.line}:${place.column}`}
                label={
                  lines.get(name)?.[place.line - 1]?.trim() ||
                  (place.relative ? `Line ${place.line}` : (place.uri.split("/").pop() ?? ""))
                }
                trailing={
                  <Text size="caption" tone="muted">
                    {place.line}:{place.column}
                  </Text>
                }
                onOpen={place.relative ? () => onOpen(place) : undefined}
              />
            ))}
          </div>
        ))}
      </div>
    </Surface>
  );
}
