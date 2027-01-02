import { lazy, Suspense } from "react";
import { useNavigationOwner, globalScopeKey } from "@app/shell/shellModes";
import { ArchiveChatDialog, useArchiveMerged } from "./ArchiveChat";
import { useBetterTitles } from "./betterTitles";
import { useChatFactsWatch } from "./chatFacts";
import { useHandedSessions } from "./handedSessions";
import { useNewChats } from "./newChats";
import { useLimitDialog } from "./openChatLimit";
import { useOnceOpen } from "@shared/hooks/useOnceOpen";
import { StartSwarmDialog } from "@features/build/swarm/StartSwarmDialog";

const ChatLimitDialog = lazy(() =>
  import("./ChatLimitDialog").then((module) => ({ default: module.ChatLimitDialog })),
);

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
  const limitLoaded = useOnceOpen(useLimitDialog((state) => state.thread !== null));
  return (
    <>
      <ArchiveChatDialog />
      <Suspense fallback={null}>{limitLoaded ? <ChatLimitDialog /> : null}</Suspense>
      <StartSwarmDialog scope={scope} />
    </>
  );
}
