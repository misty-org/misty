import { useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import {
  Badge,
  CommandPaletteInput,
  CommandPaletteLens,
  CommandPaletteScopes,
  IconButton,
  OverflowFadeText,
  Separator,
  Surface,
  cn,
  useTouch,
} from "@misty/ui";
import type { SearchScope } from "@/shared/lib/scoped_search";
import { searchKinds, type SearchKind, type SearchHit } from "./search_types";
import { prefixes, jumpPrefix } from "@misty/work/search/search_query";

const prefixNames: Record<string, string> = {
  "/": "Commands",
  "#": "This Space",
  "!": "Messages",
  "~": "Files",
};

export function SearchControls({
  kind,
  scope,
  acting,
  splitting,
  workbench,
  raw,
  actionText,
  stopActing,
  clearScope,
  filters,
  trailing,
  onChange,
}: {
  kind: SearchKind;
  scope?: SearchScope | null;
  acting?: SearchHit | null;
  splitting?: boolean;
  workbench?: boolean;
  raw: string;
  actionText?: string;
  stopActing?(): void;
  clearScope?(): void;
  filters?: readonly { prefix: string; label: string }[];
  trailing?: ReactNode;
  onChange(value: string): void;
}) {
  const touch = useTouch();
  const input = useRef<HTMLInputElement>(null);
  const filterOptions = filters ?? [
    { prefix: "@", label: "Agents" },
    ...Object.keys(prefixes).map((prefix) => ({ prefix, label: prefixNames[prefix]! })),
    ...(workbench ? [{ prefix: jumpPrefix, label: "Workspaces" }] : []),
  ];
  const trimmed = raw.trimStart();
  const activePrefix =
    filterOptions.find(({ prefix }) => trimmed.startsWith(prefix))?.prefix ?? null;
  const scopePrefix = touch && filters ? activePrefix : null;
  const shown = scopePrefix ? trimmed.slice(scopePrefix.length) : raw;
  function togglePrefix(prefix: string) {
    const remainder = trimmed.slice(activePrefix?.length ?? 0).trimStart();
    onChange(activePrefix === prefix ? remainder : prefix + remainder);
    input.current?.focus();
  }
  return (
    <>
      <div className={cn("flex min-w-0 items-center", touch && "shrink-0 gap-2 px-4 pt-1 pb-2")}>
        <Surface
          tone={touch ? "faint" : "none"}
          radius={touch ? "xl" : "none"}
          className={cn("flex min-w-0 flex-1 items-center", touch && "h-10")}
        >
          {!acting && !scope ? <CommandPaletteLens /> : null}
          {acting ? (
            <span className="flex max-w-1/2 min-w-0 flex-none items-center gap-0.5 pt-1 pl-4">
              <Badge variant="outline" className="min-w-0">
                <OverflowFadeText>{acting.title}</OverflowFadeText>
              </Badge>
              <IconButton label="Back to results" onClick={stopActing}>
                <X />
              </IconButton>
            </span>
          ) : scope ? (
            <span className="flex flex-none items-center gap-0.5 pt-1 pl-4">
              <Badge variant="outline">{scope.label}</Badge>
              <IconButton label="Search everything" onClick={() => clearScope?.()}>
                <X />
              </IconButton>
            </span>
          ) : null}
          <CommandPaletteInput
            ref={input}
            className={cn(
              "misty-search-input py-3.5",
              touch ? "min-w-0 py-0 pr-2 text-[max(1rem,16px)]" : "pr-14",
              scope || acting ? "pl-2" : "pl-2.5",
            )}
            placeholder={
              scopePrefix
                ? "Search " +
                  filterOptions.find((item) => item.prefix === scopePrefix)?.label.toLowerCase()
                : acting
                  ? splitting
                    ? "Pick where it opens"
                    : "Search actions"
                  : scope
                    ? scope.placeholder
                    : kind === "all"
                      ? "Search anything"
                      : (searchKinds.find((item) => item.id === kind)?.placeholder ?? "Search")
            }
            value={acting ? actionText : shown}
            onValueChange={(value) =>
              onChange(
                scopePrefix && !filterOptions.some((item) => value.startsWith(item.prefix))
                  ? scopePrefix + value
                  : value,
              )
            }
            onKeyDown={(event) => {
              if (scopePrefix && !shown && event.key === "Backspace") {
                event.preventDefault();
                onChange("");
                return;
              }
              if (scope && !raw && event.key === "Backspace") {
                event.preventDefault();
                clearScope?.();
              }
            }}
            inputMode={touch ? "search" : undefined}
            enterKeyHint={touch ? "search" : undefined}
            autoFocus
            aria-label="Search"
          />
          {touch && shown && !acting && (
            <IconButton
              label="Clear search"
              variant="quiet"
              onClick={() => {
                onChange(scopePrefix ?? "");
                input.current?.focus();
              }}
            >
              <X />
            </IconButton>
          )}
        </Surface>
        {trailing}
      </div>
      {!acting && !scope ? (
        <>
          {!touch && <Separator />}
          <CommandPaletteScopes
            items={filterOptions}
            current={activePrefix}
            onSelect={togglePrefix}
          />
        </>
      ) : null}
      <Separator />
    </>
  );
}
