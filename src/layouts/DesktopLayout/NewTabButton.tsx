import { Plus } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { useShortcutLabel } from "@/features/shortcuts";
import { useWorkspaceStore } from "@/features/app-windows";
import { IconButton } from "@misty/ui";

export function NewTabButton() {
  const keys = useShortcutLabel("workspace.new_tab");
  const navigate = useNavigate();
  return (
    <IconButton
      label="New tab"
      shortcut={keys}
      onClick={() => {
        const view = useWorkspaceStore.getState().newTab();
        navigate(view.route, { replace: true });
      }}
    >
      <Plus />
    </IconButton>
  );
}
