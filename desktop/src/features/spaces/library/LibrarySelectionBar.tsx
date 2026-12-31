import { useMemo } from "react";
import { FolderTree, Trash2, X } from "lucide-react";
import {
  ActionBar,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { ItemIcon } from "./LibraryMenus";
import { useLibrary } from "./LibraryProvider";
import { titleOf } from "./libraryShelf";

/** What can be done with several picked items at once. */
export function LibrarySelectionBar({ items, onDone }: { items: Artifact[]; onDone(): void }) {
  const { shelf, change, bulkDiscard } = useLibrary();
  const targets = useMemo(() => {
    const picked = new Set(items.map((item) => item.id));
    return shelf.items.filter((item) => !item.page_id && !picked.has(item.id)).slice(0, 30);
  }, [items, shelf.items]);
  const moveRows = (
    <>
      <MenuItem
        label="Top level"
        onSelect={() => {
          for (const item of items) change(item, { notebookId: null, parentArtifactId: null });
          onDone();
        }}
      />
      {targets.map((target) => (
        <MenuItem
          key={target.id}
          icon={<ItemIcon item={target} />}
          label={titleOf(target)}
          onSelect={() => {
            for (const item of items) {
              if (!shelf.isDescendant(target.id, item.id)) {
                change(
                  item,
                  target.notebook && !item.notebook
                    ? { notebookId: target.id, parentArtifactId: null }
                    : { parentArtifactId: target.id, notebookId: null },
                );
              }
            }
            onDone();
          }}
        />
      ))}
    </>
  );
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="md"
      className="mb-3 flex items-center justify-between gap-2 px-3 py-2"
    >
      <Text size="meta" weight="medium">
        {items.length} items selected
      </Text>
      <ActionBar
        label="Selected items"
        width="content"
        items={[
          ...(targets.length
            ? [
                {
                  id: "move",
                  icon: FolderTree,
                  label: "Move selected",
                  priority: 2,
                  menu: moveRows,
                  render: () => (
                    <DropdownMenu>
                      <MenuTrigger icon={FolderTree} label="Move selected" value="Move under…" />
                      <DropdownMenuContent align="end" className="max-h-72 overflow-y-auto">
                        {moveRows}
                      </DropdownMenuContent>
                    </DropdownMenu>
                  ),
                },
              ]
            : []),
          {
            id: "trash",
            icon: Trash2,
            label: "Move to Trash",
            priority: 1,
            variant: "danger",
            onSelect: () => {
              bulkDiscard(items);
              onDone();
            },
          },
        ]}
        end={
          <IconButton label="Clear selection" onClick={onDone}>
            <X />
          </IconButton>
        }
      />
    </Surface>
  );
}
