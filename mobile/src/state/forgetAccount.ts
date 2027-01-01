import { forgetBotChanges } from "@/features/bots/botChangeReads";
import { forgetInbox } from "@/features/build/repository/inboxStore";
import { forgetReviews } from "@/features/build/repository/reviewStore";
import { useHomeTab } from "@/app/shell/homeTab";
import { usePrepared } from "@/features/build/startPlace";
import { forgetProofFiles } from "@/features/build/chat_work/proofFiles";
import { forgetReads } from "@/features/build/workspaces/projectReads";
import { forgetFolders } from "@/features/build/workspaces/projects";
import { forgetAccountFolder, setKeeping } from "./accountFolder";
import { useAccount } from "./accountStore";
import { useAgents } from "./agentStore";
import { useBots } from "./botStore";
import { useCalendar } from "./calendarStore";
import { useChats } from "./chatStore";
import { useDeviceTrust } from "./deviceTrustStore";
import { useDraftFiles } from "./draftFiles";
import { useEmojiUse } from "./emojiStore";
import { useExtensionCache } from "./extensionCache";
import { useLibrary } from "./libraryStore";
import { forgetLinkPreviews } from "./linkPreviews";
import { useNotices } from "./noticeStore";
import { usePermissions } from "./permissionStore";
import { dropPictures } from "./phoneStorage";
import { useSearchUses } from "./searchStore";
import { useSharedBuildChats } from "./sharedBuildChatsStore";
import { useSharedBuildWork } from "./sharedBuildWork";
import { useShared } from "./sharedStore";
import { forgetSpaceFiles } from "./spaceFiles";
import { useSpaces } from "./spaceStore";
import { useStore } from "./store";
import { useTasks } from "./taskStore";
import { useThreads } from "./threadStore";
import { useUnsent } from "./unsentStore";
import { useWorkspaceList } from "./workspaceStore";

/** Puts a store back as it was before anyone signed in, also what of it is kept on the phone. */
const clear = <State>(store: { setState: (state: State, replace: true) => void; getInitialState: () => State }) => store.setState(store.getInitialState(), true);

/** Nothing of an account stays on this phone once its person signs out or someone else signs in. */
function forgetAccount() {
  clear(useSpaces);
  clear(useChats);
  clear(useTasks);
  clear(useLibrary);
  clear(useStore);
  clear(useBots);
  clear(useCalendar);
  clear(useDeviceTrust);
  clear(useAgents);
  clear(useNotices);
  clear(usePermissions);
  clear(useShared);
  clear(useSharedBuildChats);
  clear(useSharedBuildWork);
  clear(useSearchUses);
  clear(useEmojiUse);
  clear(useExtensionCache);
  clear(useWorkspaceList);
  clear(useHomeTab);
  clear(useThreads);
  clear(useDraftFiles);
  clear(useUnsent);
  clear(usePrepared);
  forgetReads();
  forgetBotChanges();
  forgetFolders();
  forgetReviews();
  forgetInbox();
  forgetSpaceFiles();
  forgetProofFiles();
  forgetLinkPreviews();
  void dropPictures();
}

useAccount.subscribe((state, before) => {
  if (state.account?.id === before.account?.id) return;
  if (before.account) {
    // An answer that is still on its way must not be written down for whoever comes next.
    setKeeping(false);
    forgetAccount();
    forgetAccountFolder(before.account.id);
  }
  if (state.account) setKeeping(true);
});
