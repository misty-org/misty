import { FolderInput, FolderPlus, Tag, Ungroup } from "lucide-react";
import { MenuItem, MenuSeparator, MenuSubmenu, notify } from "@misty/ui";
import type { HubThreadRow } from "./hub_live";
import type { useThreadLifecycle } from "./use_thread_lifecycle";

type Update = ReturnType<typeof useThreadLifecycle>["applyLifecycle"];

// Labels are per-reader. Only write the selected thread's explicit choice.
export async function updateThreadGroup(row: HubThreadRow, label: string, apply: Update) {
  const name = label.trim() || null;
  if (name && new TextEncoder().encode(name).length > 64)
    throw new Error("Use a shorter group name (up to 64 bytes).");
  await apply(
    row,
    { group_name: name },
    { group_name: name },
    name ? "Moved to group “" + name + "”." : "Cleared thread group.",
  );
}
export function ThreadGroupMenu({
  thread,
  groups,
  enabled,
  locked,
  edit,
  apply,
}: {
  thread: HubThreadRow;
  groups: readonly string[];
  enabled: boolean;
  locked: boolean;
  edit(create: boolean): void;
  apply: Update;
}) {
  const other = groups.filter((name) => name !== thread.group_name);
  function move(label: string) {
    if (locked) return;
    void updateThreadGroup(thread, label, apply).catch((cause) =>
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t move this thread.",
        tone: "error",
      }),
    );
  }
  return (
    <>
      {enabled && (
        <MenuSubmenu
          icon={FolderInput}
          label={thread.group_name ? "Move to group" : "Add to group"}
          disabled={locked}
        >
          <MenuItem icon={FolderPlus} label="New group" onSelect={() => edit(true)} />
          {other.length > 0 && <MenuSeparator />}
          {other.map((name) => (
            <MenuItem key={name} label={name} onSelect={() => move(name)} />
          ))}
          {thread.group_name && (
            <>
              <MenuSeparator />
              <MenuItem icon={Ungroup} label="Remove from group" onSelect={() => move("")} />
            </>
          )}
        </MenuSubmenu>
      )}
      <MenuItem icon={Tag} label="Rename group" disabled={locked} onSelect={() => edit(false)} />
    </>
  );
}
