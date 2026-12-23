import {
  CircleAlert,
  GitGraph,
  MessageCircle,
  PanelsTopLeft,
  RotateCcw,
  Smartphone,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  MenuCheckItem,
  MenuItem,
  MenuTrigger,
  chatToolIcons,
  type EditorDockAreas,
  type WorkspaceEntry,
} from "@misty/ui";
import {
  blockSideOf,
  EDITOR_LAYOUT_PRESETS,
  type EditorBlockId,
  type EditorLayoutPresetName,
} from "@/features/editor";
import { useShortcutLabel } from "@/features/shortcuts";
import { browserAvailable } from "@/shared/platform/os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  editorPath,
  workspacePath,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { EDITOR_BLOCK_COMMANDS } from "./use_editor_shortcuts";

export const EDITOR_BLOCK_META: Record<EditorBlockId, { name: string; icon: LucideIcon }> = {
  files: { name: "Files", icon: chatToolIcons.files },
  changes: { name: "Changes", icon: chatToolIcons.changes },
  history: { name: "History", icon: GitGraph },
  problems: { name: "Problems", icon: CircleAlert },
  terminal: { name: "Terminal", icon: chatToolIcons.terminal },
  browser: { name: "Browser", icon: chatToolIcons.browser },
  simulator: { name: "Simulator", icon: Smartphone },
  agent: { name: "Agent", icon: MessageCircle },
};

const BLOCK_ORDER: readonly EditorBlockId[] = [
  "files",
  "changes",
  "history",
  "problems",
  "terminal",
  "browser",
  "simulator",
  "agent",
];

const PRESET_NAMES = Object.keys(EDITOR_LAYOUT_PRESETS) as EditorLayoutPresetName[];

function BlockItem({
  id,
  shown,
  onToggle,
}: {
  id: EditorBlockId;
  shown: boolean;
  onToggle(): void;
}) {
  const shortcut = useShortcutLabel(EDITOR_BLOCK_COMMANDS[id]);
  const { icon, name } = EDITOR_BLOCK_META[id];
  return (
    <MenuCheckItem
      icon={icon}
      label={name}
      shortcut={shortcut || undefined}
      checked={shown}
      onCheckedChange={onToggle}
    />
  );
}

export function EditorToolbarMenu({
  entry,
  entries,
  areas,
  activePreset,
  onToggleBlock,
  onApplyPreset,
  onResetLayout,
}: {
  entry: WorkspaceEntry;
  entries: readonly WorkspaceEntry[];
  areas: EditorDockAreas<EditorBlockId>;
  activePreset: EditorLayoutPresetName | null;
  onToggleBlock(block: EditorBlockId): void;
  onApplyPreset(preset: EditorLayoutPresetName): void;
  onResetLayout(): void;
}) {
  const visibleBlocks = BLOCK_ORDER.filter(
    (id) => (id !== "browser" || browserAvailable()) && (id !== "simulator" || hasTauriInternals()),
  );
  const activeWorkspaces = entries.filter((item) => !item.archived);

  return (
    <div className="flex shrink-0 items-center gap-1">
      <DropdownMenu>
        <MenuTrigger variant="quiet" label="Switch workspace" value={entry.name} />
        <DropdownMenuContent align="end">
          {activeWorkspaces.map((item) => (
            <MenuCheckItem
              key={item.id}
              label={item.name}
              checked={item.id === entry.id}
              onCheckedChange={() => requestOpenRoute(editorPath(null, item.id))}
            />
          ))}
          <DropdownMenuSeparator />
          <MenuItem
            icon={PanelsTopLeft}
            label="Open in Work"
            onSelect={() => requestOpenRoute(workspacePath(null, entry.id))}
          />
        </DropdownMenuContent>
      </DropdownMenu>
      <DropdownMenu>
        <MenuTrigger iconOnly icon={Wrench} label="Editor layout and blocks" />
        <DropdownMenuContent align="end">
          {visibleBlocks.map((id) => (
            <BlockItem
              key={id}
              id={id}
              shown={Boolean(blockSideOf(areas, id))}
              onToggle={() => onToggleBlock(id)}
            />
          ))}
          <DropdownMenuSeparator />
          {PRESET_NAMES.map((preset) => (
            <MenuCheckItem
              key={preset}
              label={preset}
              checked={activePreset === preset}
              onCheckedChange={() => onApplyPreset(preset)}
            />
          ))}
          <DropdownMenuSeparator />
          <MenuItem icon={RotateCcw} label="Reset layout" onSelect={onResetLayout} />
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
