import { SettingsWorkspace } from "@/features/settings";
import { WorkspaceOverlay } from "@misty-ui/desktop";
type OverlayProps = {
  open: boolean;
  onClose: () => void;
};
export function SettingsOverlay(props: OverlayProps) {
  return (
    <WorkspaceOverlay {...props} ariaLabel="Settings" size="large">
      <SettingsWorkspace presentation="overlay" onClose={props.onClose} />
    </WorkspaceOverlay>
  );
}
