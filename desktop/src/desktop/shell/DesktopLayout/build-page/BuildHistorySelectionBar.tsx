import { Archive, GitPullRequest, Pin, Tag, Trash2, X } from "lucide-react";
import {
  ActionBar,
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuTrigger,
  Surface,
  Text,
} from "@misty/ui";
import { THREAD_LABEL_PRESETS, type BuildThreadLabel } from "./build_threads";

/** What can be done with the chats picked in Build's history. */
export function BuildHistorySelectionBar({
  count,
  onTogglePin,
  onLabel,
  onPullRequests,
  onToggleArchive,
  onDelete,
  onClear,
}: {
  count: number;
  onTogglePin(): void;
  onLabel(label: BuildThreadLabel): void;
  onPullRequests(): void;
  onToggleArchive(): void;
  onDelete(): void;
  onClear(): void;
}) {
  const labels = THREAD_LABEL_PRESETS.map((preset) => (
    <MenuCheckItem
      key={preset.id}
      label={preset.name}
      checked={false}
      closeOnSelect
      onCheckedChange={() => onLabel(preset)}
    />
  ));
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="md"
      className="flex items-center justify-between gap-2 px-3 py-1.5"
    >
      <Text size="meta" weight="medium" className="shrink-0">
        {count} selected
      </Text>
      <ActionBar
        label="Actions for the selected threads"
        size="sm"
        width="content"
        items={[
          {
            id: "pin",
            icon: Pin,
            label: "Toggle pin",
            variant: "secondary",
            priority: 3,
            onSelect: onTogglePin,
          },
          {
            id: "label",
            icon: Tag,
            label: "Apply label",
            priority: 2,
            menu: labels,
            render: (mode) => (
              <DropdownMenu>
                <MenuTrigger
                  icon={Tag}
                  size="sm"
                  label="Apply label"
                  value="Label…"
                  iconOnly={mode === "icon"}
                />
                <DropdownMenuContent align="end">{labels}</DropdownMenuContent>
              </DropdownMenu>
            ),
          },
          {
            id: "pulls",
            icon: GitPullRequest,
            label: "Pull requests",
            variant: "secondary",
            priority: 1,
            onSelect: onPullRequests,
          },
          {
            id: "archive",
            icon: Archive,
            label: "Archive / Restore",
            variant: "secondary",
            priority: 4,
            onSelect: onToggleArchive,
          },
          {
            id: "delete",
            icon: Trash2,
            label: "Delete",
            variant: "danger",
            priority: 5,
            onSelect: onDelete,
          },
          { id: "clear", icon: X, label: "Clear", priority: 6, onSelect: onClear },
        ]}
      />
    </Surface>
  );
}
