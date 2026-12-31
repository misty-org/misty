import { useRef, type ReactNode } from "react";
import { FileText, Galaxy, Hammer, Layers, MessagesSquare, TerminalSquare, X } from "lucide-react";
import {
  Badge,
  CommandPaletteInput,
  CommandPaletteScopeMenu,
  IconButton,
  OverflowFadeText,
  Separator,
  Surface,
  Text,
  cn,
  type CommandPaletteScopeOption,
} from "@misty-ui/desktop";
import type { SearchScope } from "@/shared/lib/scopedSearch";
import { searchKinds, type SearchDrilldown, type SearchHit, type SearchKind } from "./searchTypes";

export type FilterKind = Exclude<SearchKind, "all">;

export const desktopScopeOptions: readonly CommandPaletteScopeOption[] = [
  { id: "workspaces", label: "Build & Bots", prefix: "@", icon: Hammer },
  { id: "commands", label: "Commands", prefix: "/", icon: TerminalSquare },
  { id: "files", label: "Files", prefix: "~", icon: FileText },
  { id: "space", label: "This Space", prefix: "#", icon: Galaxy },
  { id: "messages", label: "Messages", prefix: "!", icon: MessagesSquare },
  { id: "tabs", label: "Open tabs", icon: Layers },
];

const triggerToKind: Record<string, FilterKind> = {
  "@": "workspaces",
  "/": "commands",
  ">": "commands",
  "~": "files",
  "#": "space",
  "!": "messages",
};

export function parseInitialFilter(raw: string): { filter: FilterKind | null; text: string } {
  const trimmed = raw.trimStart();
  if (!trimmed) return { filter: null, text: "" };
  if (trimmed.startsWith("w:")) return { filter: "workspaces", text: trimmed.slice(2).trimStart() };
  const first = trimmed[0];
  if (first && first in triggerToKind) {
    return { filter: triggerToKind[first]!, text: trimmed.slice(1).trimStart() };
  }
  return { filter: null, text: raw };
}

export function SearchControls({
  filter,
  scope,
  drilldown,
  acting,
  splitting,
  raw,
  actionText,
  drilldownText,
  scopeMenuOpen,
  contextLabel,
  onScopeMenuOpenChange,
  onSelectFilter,
  stopActing,
  stopDrilldown,
  clearScope,
  trailing,
  onChange,
}: {
  filter: FilterKind | null;
  scope?: SearchScope | null;
  drilldown?: SearchDrilldown | null;
  acting?: SearchHit | null;
  splitting?: boolean;
  raw: string;
  actionText?: string;
  drilldownText?: string;
  scopeMenuOpen?: boolean;
  contextLabel?: string;
  onScopeMenuOpenChange?(open: boolean): void;
  onSelectFilter(next: FilterKind | null): void;
  stopActing?(): void;
  stopDrilldown?(): void;
  clearScope?(): void;
  trailing?: ReactNode;
  onChange(value: string): void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const value = acting ? (actionText ?? "") : drilldown ? (drilldownText ?? "") : raw;
  const activeKind: SearchKind = scope ? "files" : (filter ?? "all");

  const handleValueChange = (next: string) => {
    if (!acting && !drilldown && !scope && !filter) {
      // Typed or pasted, a prefix narrows the search and is never searched for itself.
      const narrowed = parseInitialFilter(next);
      if (narrowed.filter) {
        onSelectFilter(narrowed.filter);
        onChange(narrowed.text);
        return;
      }
    }
    onChange(next);
  };

  return (
    <>
      <div className="flex min-w-0 items-center">
        <Surface tone="none" radius="none" className="flex min-w-0 flex-1 items-center gap-1.5">
          {acting ? (
            <span className="flex max-w-1/2 min-w-0 flex-none items-center gap-0.5 pl-3">
              <Badge variant="outline" className="min-w-0">
                <OverflowFadeText>{acting.title}</OverflowFadeText>
              </Badge>
              <IconButton size="sm" label="Close actions" onClick={stopActing}>
                <X />
              </IconButton>
            </span>
          ) : drilldown ? (
            <span className="flex max-w-1/2 min-w-0 flex-none items-center gap-0.5 pl-3">
              <Badge variant="outline" className="min-w-0">
                <OverflowFadeText>{drilldown.label}</OverflowFadeText>
              </Badge>
              <IconButton size="sm" label="Close this list" onClick={stopDrilldown}>
                <X />
              </IconButton>
            </span>
          ) : scope ? (
            <span className="flex flex-none items-center gap-0.5 pl-3">
              <Badge variant="outline">{scope.label}</Badge>
              <IconButton
                size="sm"
                label="Clear, and search everything"
                onClick={() => clearScope?.()}
              >
                <X />
              </IconButton>
            </span>
          ) : (
            <CommandPaletteScopeMenu
              items={desktopScopeOptions}
              current={filter}
              open={scopeMenuOpen}
              onOpenChange={onScopeMenuOpenChange}
              onSelect={(next) => onSelectFilter(next as FilterKind | null)}
              onCloseFocus={() => input.current?.focus()}
            />
          )}
          <CommandPaletteInput
            ref={input}
            className={cn("misty-search-input py-3 pr-2 pl-1")}
            placeholder={
              acting
                ? splitting
                  ? "Pick where it opens"
                  : "Filter actions"
                : drilldown
                  ? drilldown.placeholder
                  : scope
                    ? scope.placeholder
                    : activeKind === "all"
                      ? "Search anything, or type / for commands"
                      : (searchKinds.find((item) => item.id === activeKind)?.placeholder ??
                        "Search")
            }
            value={value}
            onValueChange={handleValueChange}
            onKeyDown={(event) => {
              if (event.key === "Backspace" && !value) {
                if (acting) {
                  event.preventDefault();
                  stopActing?.();
                } else if (drilldown) {
                  event.preventDefault();
                  stopDrilldown?.();
                } else if (scope) {
                  event.preventDefault();
                  clearScope?.();
                } else if (filter) {
                  event.preventDefault();
                  onSelectFilter(null);
                }
              }
            }}
            autoFocus
            aria-label="Search"
          />
          {value ? (
            <IconButton
              size="sm"
              label="Clear"
              className="mr-1.5 flex-none"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                onChange("");
                input.current?.focus();
              }}
            >
              <X />
            </IconButton>
          ) : null}
          {!acting && !drilldown && !scope && contextLabel ? (
            <Text size="caption" tone="muted" className="mr-3 hidden flex-none sm:inline">
              {contextLabel}
            </Text>
          ) : null}
        </Surface>
        {trailing}
      </div>
      <Separator />
    </>
  );
}
