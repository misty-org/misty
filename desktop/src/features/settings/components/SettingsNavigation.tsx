import { NavGroupHeading, NavList, NavRow, OverflowFadeText } from "@misty-ui/desktop";
import type { LucideIcon } from "lucide-react";

export interface DesktopSettingsNavEntry<Id extends string = string> {
  id: Id;
  label: string;
  icon?: LucideIcon;
  group?: string;
}

export function SettingsNavigation<Id extends string>(props: {
  items: readonly DesktopSettingsNavEntry<Id>[];
  activeId: Id;
  label: string;
  onSelect: (id: Id) => void;
}) {
  const groups: { label?: string; items: DesktopSettingsNavEntry<Id>[] }[] = [];
  for (const entry of props.items) {
    const last = groups[groups.length - 1];
    if (last && last.label === entry.group) {
      last.items.push(entry);
    } else {
      groups.push({ label: entry.group, items: [entry] });
    }
  }

  return (
    <nav
      aria-label={props.label}
      className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-3 space-y-4"
    >
      {groups.map((group, index) => (
        <div key={group.label ?? `group-${index}`} className="space-y-1">
          {group.label ? <NavGroupHeading name={group.label} tone="page" /> : null}
          <NavList className="gap-1">
            {group.items.map((entry) => {
              const Icon = entry.icon;
              return (
                <NavRow
                  key={entry.id}
                  tone="page"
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
        </div>
      ))}
    </nav>
  );
}
