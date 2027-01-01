import type { WorkspaceView } from "@app/windows";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@app/shell/shellModes";
import { BuildSidebar } from "./BuildSidebar";

type Open = (view: WorkspaceView) => void;

export function WorkbenchViews({ onOpen }: { onOpen: Open }) {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  return <BuildSidebar key={scope} account={account} scope={scope} onOpen={onOpen} />;
}
