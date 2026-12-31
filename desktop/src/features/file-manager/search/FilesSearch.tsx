// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import type { LucideIcon } from "lucide-react";
import {
  useEffect,
  useId,
  useState,
  type KeyboardEvent,
  type ReactElement,
  type ReactNode,
  type RefObject,
} from "react";
import {
  Popover,
  PopoverAnchor,
  PopoverContent,
  SearchField,
  SuggestionItem,
  Text,
} from "@misty-ui/desktop";
import { disk, type FileEntry } from "@/features/file-access";
import { itemIcon } from "@/features/file-manager/views/FileItems";
import { diskItem, parentOf, type FilesPlace } from "@/features/file-manager/model";

export interface SearchLocation {
  id: string;
  label: string;
  detail: string;
  icon: LucideIcon | ReactElement;
  place: FilesPlace;
}

export interface SearchSuggest {
  locations: SearchLocation[];
  onPlace(place: FilesPlace): void;
  onEntry(entry: FileEntry): void;
}

const wordStarts = (name: string, needle: string) =>
  ` ${name.toLocaleLowerCase()}`.includes(` ${needle}`);

function useIndexHits(query: string, on: boolean) {
  const [hits, setHits] = useState<FileEntry[]>([]);
  useEffect(() => {
    const needle = query.trim();
    setHits([]);
    if (!on || !needle) return;
    let live = true;
    const timer = window.setTimeout(() => {
      void disk.search(needle, null, 8).then(
        (found) => live && setHits(found),
        () => undefined,
      );
    }, 160);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [query, on]);
  return hits;
}

type Row = {
  key: string;
  group: "Locations" | "Files";
  run(): void;
  node: (props: { id: string; selected: boolean }) => ReactNode;
};

export function FilesSearch({
  query,
  onQuery,
  searchRef,
  label,
  suggest,
}: {
  query: string;
  onQuery(query: string): void;
  searchRef: RefObject<HTMLInputElement | null>;
  label: string;
  suggest?: SearchSuggest;
}) {
  const [focused, setFocused] = useState(false);
  // Nothing is picked until an arrow key picks it, so Enter never jumps somewhere on its own.
  const [active, setActive] = useState(-1);
  const listId = useId();
  const needle = query.trim().toLocaleLowerCase();
  const hits = useIndexHits(query, focused);
  useEffect(() => setActive(-1), [needle]);

  const close = () => {
    onQuery("");
    setFocused(false);
    searchRef.current?.blur();
  };
  const rows: Row[] = [];
  if (suggest && needle) {
    for (const location of suggest.locations
      .filter((each) => wordStarts(each.label, needle))
      .slice(0, 8))
      rows.push({
        key: `place:${location.id}`,
        group: "Locations",
        run: () => {
          suggest.onPlace(location.place);
          close();
        },
        node: (props) => (
          <SuggestionItem
            {...props}
            icon={location.icon}
            label={location.label}
            detail={location.detail}
          />
        ),
      });
    for (const hit of hits)
      rows.push({
        key: `file:${hit.path}`,
        group: "Files",
        run: () => {
          suggest.onEntry(hit);
          close();
        },
        node: (props) => (
          <SuggestionItem
            {...props}
            icon={itemIcon(diskItem(hit))}
            label={hit.name}
            detail={parentOf(hit.path)}
          />
        ),
      });
  }
  const open = focused && rows.length > 0;
  const optionId = (index: number) => `${listId}-${index}`;

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!open) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const down = event.key === "ArrowDown";
      setActive((now) =>
        now < 0
          ? down
            ? 0
            : rows.length - 1
          : (now + (down ? 1 : -1) + rows.length) % rows.length,
      );
    } else if (event.key === "Enter" && rows[active]) {
      event.preventDefault();
      rows[active].run();
    }
  };

  let group: Row["group"] | null = null;
  return (
    <Popover open={open}>
      <PopoverAnchor asChild>
        <div className="w-64 shrink-0">
          <SearchField
            ref={searchRef}
            aria-label={label}
            aria-expanded={open}
            aria-controls={open ? listId : undefined}
            aria-activedescendant={open && rows[active] ? optionId(active) : undefined}
            aria-autocomplete="list"
            role="combobox"
            placeholder="Search"
            framed
            containerClassName="w-full"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            onClear={() => onQuery("")}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onKeyDown={onKeyDown}
          />
        </div>
      </PopoverAnchor>
      {/* The keyboard stays in the field, so the popover never takes focus or closes by itself. */}
      <PopoverContent
        size="xl"
        kind="list"
        align="end"
        aria-label="Search results"
        onOpenAutoFocus={(event) => event.preventDefault()}
        onCloseAutoFocus={(event) => event.preventDefault()}
        onInteractOutside={(event) => event.preventDefault()}
        onEscapeKeyDown={(event) => {
          event.preventDefault();
          onQuery("");
        }}
        onMouseDown={(event) => event.preventDefault()}
      >
        <div
          id={listId}
          role="listbox"
          aria-label="Search results"
          className="max-h-96 min-w-0 overflow-y-auto"
        >
          {rows.map((row, index) => {
            const heading = row.group !== group;
            group = row.group;
            return (
              <div key={row.key} role="presentation" onClick={row.run}>
                {heading ? (
                  <div className="px-2 pt-2 pb-1">
                    <Text size="caption" tone="muted">
                      {row.group}
                    </Text>
                  </div>
                ) : null}
                {row.node({ id: optionId(index), selected: index === active })}
              </div>
            );
          })}
        </div>
      </PopoverContent>
    </Popover>
  );
}
