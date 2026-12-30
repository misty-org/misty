import { isValidElement, type ReactElement, type ReactNode } from "react";
import { History, Layers, RotateCcw, Trash2 } from "lucide-react";
import {
  CommandGroup,
  CommandItem,
  CommandSeparator,
  CountMark,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
} from "@misty/ui";
import {
  closedItemViews,
  pageOfRoute,
  useWorkspaceStore,
  type ClosedWorkspaceItem,
  type MistyPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { useShortcutLabel } from "@/features/shortcuts";

export type TabFaceOf = (view: WorkspaceView) => { label: string; icon: ReactNode };

export interface ClosedTabEntry {
  index: number;
  key: string;
  label: string;
  icon?: ReactElement;
  subtitle: string;
  age?: string;
  isGroup: boolean;
  tabCount: number;
  keywords: string[];
}

function asMenuIcon(icon: ReactNode): ReactElement | undefined {
  return isValidElement(icon) ? icon : undefined;
}

const PAGE_NAMES: Record<MistyPage, string> = {
  work: "Build",
  bots: "Bots",
  office: "Office",
  automations: "Automations",
  browser: "Browser",
  files: "Files",
  calendar: "Calendar",
  tasks: "Tasks",
  chats: "Social",
  library: "Library",
  hub: "Hub",
};

function formatClosedAge(closedAt?: number): string | undefined {
  if (!closedAt) return undefined;
  const elapsedMs = Math.max(0, Date.now() - closedAt);
  const minutes = Math.floor(elapsedMs / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  return `${days}d`;
}

function describeClosedItem(
  item: ClosedWorkspaceItem,
  index: number,
  faceOf: TabFaceOf,
): ClosedTabEntry {
  const views = closedItemViews(item);
  const isGroup = views.length > 1;
  const primaryFace = faceOf(item.view);
  const pageName = PAGE_NAMES[pageOfRoute(item.view.route)] ?? "Tab";
  const age = formatClosedAge(item.closedAt);

  if (isGroup) {
    const names = views.map((view) => faceOf(view).label);
    const label = item.tab?.title?.trim() || primaryFace.label;
    const preview = names
      .filter((name) => name !== label)
      .slice(0, 3)
      .join(", ");
    const subtitle = preview
      ? `${views.length} tabs, ${preview}`
      : `${views.length} tabs, ${pageName}`;
    return {
      index,
      key: `${item.view.id}:${item.closedAt ?? index}`,
      label,
      icon: <Layers aria-hidden="true" />,
      subtitle,
      age,
      isGroup: true,
      tabCount: views.length,
      keywords: [label, pageName, "group", "tabs", ...names],
    };
  }

  return {
    index,
    key: `${item.view.id}:${item.closedAt ?? index}`,
    label: item.tab?.title?.trim() || primaryFace.label,
    icon: asMenuIcon(primaryFace.icon),
    subtitle: pageName,
    age,
    isGroup: false,
    tabCount: 1,
    keywords: [primaryFace.label, pageName, item.view.route],
  };
}

export function useClosedTabEntries(faceOf: TabFaceOf, limit = 15): ClosedTabEntry[] {
  const closedItems = useWorkspaceStore((state) => state.closedItems);
  return closedItems.slice(0, limit).map((item, index) => describeClosedItem(item, index, faceOf));
}

/**
 * Right-click menu rows for reopening closed tabs or grouped panes, used on both individual tabs
 * and empty space in the tab strip.
 */
export function ClosedTabMenuItems({
  faceOf,
  onReopen,
}: {
  faceOf: TabFaceOf;
  onReopen(view: WorkspaceView): void;
}) {
  const entries = useClosedTabEntries(faceOf, 15);
  const reopenShortcut = useShortcutLabel("workspace.reopen_tab");
  if (!entries.length) return null;

  const top = entries[0]!;
  const reopen = (index: number) => {
    const restored = useWorkspaceStore.getState().reopenClosedView(index);
    if (restored) onReopen(restored);
  };

  return (
    <>
      <MenuItem
        icon={top.isGroup ? Layers : RotateCcw}
        label={top.isGroup ? `Reopen group (${top.tabCount})` : "Reopen closed tab"}
        shortcut={reopenShortcut || undefined}
        onSelect={() => reopen(0)}
      />
      <MenuSubmenu icon={History} label="Recently closed" width="lg">
        {entries.map((entry) => (
          <MenuItem
            key={entry.key}
            icon={entry.icon}
            label={entry.label}
            shortcut={!entry.isGroup ? entry.age : undefined}
            count={
              entry.isGroup ? (
                <CountMark count={entry.tabCount} label={`${entry.tabCount} tabs`} />
              ) : undefined
            }
            onSelect={() => reopen(entry.index)}
          />
        ))}
        <MenuSeparator />
        <MenuItem
          icon={Trash2}
          label="Clear history"
          danger
          onSelect={() => useWorkspaceStore.getState().clearClosedViews()}
        />
      </MenuSubmenu>
    </>
  );
}

/**
 * The recently closed tabs and tab groups at the end of a New Tab popover (`+`), each with its real
 * icon, context subtitle and relative age, and a last row that forgets them all.
 */
export function RecentlyClosedCommandSection({
  faceOf,
  onReopen,
  limit = 8,
}: {
  faceOf: TabFaceOf;
  onReopen(view: WorkspaceView): void;
  limit?: number;
}) {
  const entries = useClosedTabEntries(faceOf, limit);
  if (!entries.length) return null;

  const reopen = (index: number) => {
    const restored = useWorkspaceStore.getState().reopenClosedView(index);
    if (restored) onReopen(restored);
  };

  return (
    <>
      <CommandSeparator />
      <CommandGroup>
        {entries.map((entry) => (
          <CommandItem
            key={entry.key}
            value={`closed:${entry.key}`}
            icon={entry.icon}
            label={entry.label}
            description={entry.subtitle}
            shortcut={entry.age}
            keywords={entry.keywords}
            onSelect={() => reopen(entry.index)}
          />
        ))}
        <CommandItem
          value="closed:clear"
          icon={Trash2}
          label="Clear recently closed"
          onSelect={() => useWorkspaceStore.getState().clearClosedViews()}
        />
      </CommandGroup>
    </>
  );
}
