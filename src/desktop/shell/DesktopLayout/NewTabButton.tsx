import { FilePlus2, Plus } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { useShortcutLabel } from "@/features/shortcuts";
import { useWorkspaceStore } from "@/features/app-windows";
import { usePluginNewFiles } from "@/features/plugins";
import { DropdownMenu, DropdownMenuContent, MenuTrigger, IconButton, MenuItem } from "@misty/ui";

export function NewTabButton() {
  const keys = useShortcutLabel("workspace.new_tab");
  const navigate = useNavigate();
  const files = usePluginNewFiles();
  const button = (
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
  if (!files.length) return button;
  return (
    <div className="flex shrink-0 items-center">
      {button}
      <DropdownMenu>
        <MenuTrigger label="New file from template" icon={FilePlus2} iconOnly />
        <DropdownMenuContent align="end">
          {files.map((file) => (
            <MenuItem key={file.id} label={file.title()} onSelect={file.run} />
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
