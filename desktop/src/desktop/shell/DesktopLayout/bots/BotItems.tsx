import { Pencil, Trash2 } from "lucide-react";
import { MenuItem, RenameItemDialog } from "@misty/ui";
import type { StoredBotRecord } from "@/features/sessions";
import { saveBotChange } from "./bot_cards";

/** What a Bot offers wherever it is named: its row in the sidebar and its own header. */
export function BotItems({ onRename, onDelete }: { onRename(): void; onDelete(): void }) {
  return (
    <>
      <MenuItem icon={Pencil} label="Rename" onSelect={onRename} />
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
