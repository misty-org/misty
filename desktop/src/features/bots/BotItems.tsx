import { Archive, ArchiveRestore, Copy, Pencil, Trash2 } from "lucide-react";
import { MenuItem, RenameItemDialog } from "@misty-ui/desktop";
import type { StoredBotRecord } from "@features/agents/sessions";
import { saveBotChange } from "./botCards";

/** What a Bot offers wherever it is named: its row in the sidebar and its own header. */
export function BotItems({
  archived = false,
  onRename,
  onClone,
  onArchive,
  onDelete,
}: {
  archived?: boolean;
  onRename(): void;
  onClone?(): void;
  onArchive?(): void;
  onDelete(): void;
}) {
  return (
    <>
      <MenuItem icon={Pencil} label="Rename" onSelect={onRename} />
      {onClone ? <MenuItem icon={Copy} label="Duplicate" onSelect={onClone} /> : null}
      {onArchive ? (
        <MenuItem
          icon={archived ? ArchiveRestore : Archive}
          label={archived ? "Restore" : "Archive"}
          onSelect={onArchive}
        />
      ) : null}
      <MenuItem icon={Trash2} label="Delete" danger onSelect={onDelete} />
    </>
  );
}

export function RenameBotDialog({ bot, onClose }: { bot: StoredBotRecord; onClose(): void }) {
  return (
    <RenameItemDialog
      key={bot.botId}
      title="Rename Bot"
      initialName={bot.name}
      onConfirm={(name) => saveBotChange(bot, { name }, `Renamed to ${name}`)}
      onClose={onClose}
    />
  );
}
