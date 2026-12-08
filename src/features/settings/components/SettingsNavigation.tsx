import { NavList, NavRow, OverflowFadeText } from "@misty/ui";
import type { LucideIcon } from "lucide-react";
export interface DesktopSettingsNavEntry<Id extends string = string> {
  id: Id;
  label: string;
  icon?: LucideIcon;
}
export function SettingsNavigation<Id extends string>(props: {
  items: readonly DesktopSettingsNavEntry<Id>[];
  activeId: Id;
  label: string;
  onSelect: (id: Id) => void;
}) {
  return (
    <nav aria-label={props.label} className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-3">
      <NavList>
        {props.items.map((entry) => {
          const Icon = entry.icon;
          return (
            <NavRow
              key={entry.id}
              tone="page"
              compact
              current={props.activeId === entry.id}
              data-settings-nav-entry={entry.id}
              data-misty-window-drag-block="true"
              onClick={() => props.onSelect(entry.id)}
            >
              {Icon ? <Icon aria-hidden /> : null}
              <OverflowFadeText>{entry.label}</OverflowFadeText>
            </NavRow>
          );
        })}
      </NavList>
    </nav>
  );
}
