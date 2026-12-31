import {
  useNavigationOwner,
  globalScopeKey,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { ArchiveChatDialog, useArchiveMerged } from "./ArchiveChat";
import { useBetterTitles } from "./betterTitles";
import { useChatFactsWatch } from "./chatFacts";
import { ChatLimitDialog } from "./ChatLimit";
import { useHandedSessions } from "./handedSessions";
import { useNewChats } from "./newChats";
import { StartSwarmDialog } from "@/desktop/shell/DesktopLayout/build-page/swarm/StartSwarmDialog";

/**
 * What has to go on for the Build list on every page of a window: chats Misty started appear, titles follow the work,
 * and chats whose pull request was merged leave. It also holds the list's own dialogs. Mounted once in a window.
 */
export function BuildListKeeper() {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  return <Keeper key={scope} account={account} scope={scope} />;
}

function Keeper({ account, scope }: { account: string; scope: string }) {
  useChatFactsWatch(scope);
  useNewChats(account, scope);
  useHandedSessions(account, scope);
  useBetterTitles(scope);
  useArchiveMerged(scope);
  return (
    <>
      <ArchiveChatDialog />
      <ChatLimitDialog />
      <StartSwarmDialog scope={scope} />
    </>
  );
}
