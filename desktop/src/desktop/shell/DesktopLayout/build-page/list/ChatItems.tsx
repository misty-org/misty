import { GitMerge, Gauge, StickyNote } from "lucide-react";
import { MenuCheckItem, MenuItem, MenuSeparator } from "@misty-ui/desktop";
import {
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { openChatLimit } from "./ChatLimit";
import { writeChatNote } from "./ChatNote";

/** What Misty keeps for one chat: its note, its limit and when it leaves the list. In its row's menu. */
export function ChatItems({
  scope,
  thread,
  onOpen,
}: {
  scope: string;
  thread: BuildThread;
  /** Opens the chat, where its note is written. */
  onOpen(): void;
}) {
  return (
    <>
      <MenuItem
        icon={StickyNote}
        label={thread.note?.trim() ? "Edit note" : "Add note"}
        onSelect={() => {
          onOpen();
          writeChatNote(scope, thread);
        }}
      />
      {thread.started ? (
        <MenuItem icon={Gauge} label="Set limit" onSelect={() => openChatLimit(thread)} />
      ) : null}
      <MenuCheckItem
        icon={GitMerge}
        label="Archive when merged"
        checked={Boolean(thread.archiveOnMerge)}
        onCheckedChange={(on) =>
          updateBuildThread(scope, thread.id, { archiveOnMerge: on ? true : undefined }, false)
        }
      />
      <MenuSeparator />
    </>
  );
}
