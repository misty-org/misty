import { useRef } from "react";
import { X } from "lucide-react";
import {
  Badge,
  CommandPaletteInput,
  CommandPaletteLens,
  CommandPaletteScopes,
  IconButton,
  OverflowFadeText,
  Separator,
  cn,
} from "@misty/ui";
import type { SearchScope } from "@/shared/lib/scoped_search";
import { searchKinds, type SearchKind, type SearchHit } from "./search_types";
import { prefixes, jumpPrefix } from "./search_query";
import { useSearchDialog } from "./search_store";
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
  onChange,
}: {
  kind: SearchKind;
  scope: SearchScope | null;
  acting: SearchHit | null;
  splitting: boolean;
  workbench: boolean;
  raw: string;
  actionText: string;
  stopActing(): void;
  onChange(value: string): void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const filterOptions = [
    { prefix: "@", label: "Agents" },
    ...Object.keys(prefixes).map((prefix) => ({ prefix, label: prefixNames[prefix]! })),
    ...(workbench ? [{ prefix: jumpPrefix, label: "Workspaces" }] : []),
  ];
  const trimmed = raw.trimStart();
  const activePrefix =
    filterOptions.find(({ prefix }) => trimmed.startsWith(prefix))?.prefix ?? null;
  function togglePrefix(prefix: string) {
    const remainder = trimmed.slice(activePrefix?.length ?? 0).trimStart();
    onChange(activePrefix === prefix ? remainder : prefix + remainder);
    input.current?.focus();
  }
  return (
    <>
      <div className="flex min-w-0 items-center">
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
            <IconButton
              label="Search everything"
              onClick={() => useSearchDialog.getState().clearScope()}
            >
              <X />
            </IconButton>
          </span>
        ) : null}
        <CommandPaletteInput
          ref={input}
          className={cn("misty-search-input py-3.5 pr-14", scope || acting ? "pl-2" : "pl-2.5")}
          placeholder={
            acting
              ? splitting
                ? "Pick where it opens"
                : "Search actions"
              : scope
                ? scope.placeholder
                : kind === "all"
                  ? "Search anything"
                  : (searchKinds.find((item) => item.id === kind)?.placeholder ?? "Search")
          }
          value={acting ? actionText : raw}
          onValueChange={onChange}
          onKeyDown={(event) => {
            if (scope && !raw && event.key === "Backspace") {
              event.preventDefault();
              useSearchDialog.getState().clearScope();
            }
          }}
          autoFocus
        />
      </div>
      {!acting && !scope ? (
        <>
          <Separator />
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
