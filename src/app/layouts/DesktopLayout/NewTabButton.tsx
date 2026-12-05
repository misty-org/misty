import { Plus } from "lucide-react";
import { useShortcutLabel } from "@/features/shortcuts";
import { IconButton } from "@misty/ui";
import { useSearchDialog } from "./search/search_store";

export function NewTabButton() {
  const keys = useShortcutLabel("workspace.new_tab");
  return (
    <IconButton
      label="New tab"
      shortcut={keys}
      onClick={() => useSearchDialog.getState().setOpen(true)}
    >
      <Plus />
    </IconButton>
  );
}
