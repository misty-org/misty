import { forgetInbox } from "@/repository/inbox_store";
import { forgetReviews } from "@/repository/review_store";
import { forgetReads } from "@/workspaces/project_reads";
import { forgetFolders } from "@/workspaces/projects";
import { forgetAccountFolder, setKeeping } from "./account_folder";
import { useAccount } from "./account_store";
import { useAgents } from "./agent_store";
import { useBots } from "./bot_store";
import { useCalendar } from "./calendar_store";
import { useChats } from "./chat_store";
import { useDeviceTrust } from "./device_trust_store";
import { useDraftFiles } from "./draft_files";
import { useEmojiUse } from "./emoji_store";
import { useLibrary } from "./library_store";
import { forgetLinkPreviews } from "./link_previews";
import { useMemory } from "./memory_store";
import { useNotices } from "./notice_store";
import { dropPictures } from "./phone_storage";
import { useSearchUses } from "./search_store";
import { forgetSpaceFiles } from "./space_files";
import { useSpaces } from "./space_store";
import { useStore } from "./store";
import { useTasks } from "./task_store";
import { useThreads } from "./thread_store";
import { useWorkspaceList } from "./workspace_store";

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
  clear(useMemory);
  clear(useDeviceTrust);
  clear(useAgents);
  clear(useNotices);
  clear(useSearchUses);
  clear(useEmojiUse);
  clear(useWorkspaceList);
  clear(useThreads);
  clear(useDraftFiles);
  forgetReads();
  forgetFolders();
  forgetReviews();
  forgetInbox();
  forgetSpaceFiles();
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
