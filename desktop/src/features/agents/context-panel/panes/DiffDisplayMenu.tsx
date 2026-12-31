import { MoreHorizontal } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
} from "@misty-ui/desktop";
import type { useDiffDisplay } from "@/features/settings/diffDisplay";

/** How the changes are shown: their layout, wrapping and whitespace, and folding every file. */
export function DiffDisplayMenu({
  display,
  onFoldAll,
  onRefresh,
}: {
  display: ReturnType<typeof useDiffDisplay>;
  onFoldAll(fold: boolean): void;
  onRefresh(): void;
}) {
  const { layout, wrap, hideWhitespace } = display;
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="Diff display options" />
      <DropdownMenuContent align="end">
        <MenuRadioGroup
          value={layout}
          onValueChange={(value) => display.onLayoutChange(value as typeof layout)}
        >
          <MenuRadioItem value="auto" label="Auto layout" />
          <MenuRadioItem value="unified" label="Unified diff" />
          <MenuRadioItem value="split" label="Split diff" />
        </MenuRadioGroup>
        <MenuSeparator />
        <MenuItem
          label={wrap ? "Disable word wrap" : "Word wrap"}
          onSelect={() => display.onWrapChange(!wrap)}
        />
        <MenuItem
          label={hideWhitespace ? "Show whitespace" : "Hide whitespace"}
          onSelect={() => display.onHideWhitespaceChange(!hideWhitespace)}
        />
        <MenuSeparator />
        <MenuItem label="Unfold all" onSelect={() => onFoldAll(false)} />
        <MenuItem label="Fold all" onSelect={() => onFoldAll(true)} />
        <MenuSeparator />
        <MenuItem label="Refresh" onSelect={onRefresh} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
