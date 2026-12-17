// Orca terminal-pane/clipboard/terminal-pane-menu-copy-actions.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { notify } from "@misty/ui";
import { terminalAPI, type TerminalState } from "./terminal_api";
import { useTerminalLive } from "./terminal_live";

export function clearPaneTitle(scope: string, id: string) {
  const label = useTerminalLive.getState().byId[id]?.customLabel;
  if (!label) return;
  // Empty clears the host override and restores the shell's live title.
  void terminalAPI
    .label(scope, id, "")
    .catch(() => notify({ message: "Couldn't clear the pane title.", tone: "error" }));
}

export async function copySessionId(
  scope: string,
  owner: TerminalState,
  sessionId: string,
  current: () => boolean,
) {
  const active = () => current() && useTerminalLive.getState().byId[owner.id] === owner;
  if (!active() || !sessionId || sessionId.length > 512 || /[\s\p{Cc}]/u.test(sessionId)) return;
  // The native command checks live foreground and linked local conversation
  // ownership again. Never use an ID scraped from terminal text, cwd or title.
  const verified = async () => {
    const chat = await terminalAPI.chat(scope, owner.id);
    if (
      !active() ||
      !chat?.messages.length ||
      chat.engine !== owner.agent ||
      chat.sessionId !== sessionId
    )
      throw new Error("The active agent session changed.");
    return sessionId;
  };
  try {
    if (typeof ClipboardItem === "function" && navigator.clipboard.write) {
      // WebKit requires write() during this user gesture. Resolve its data
      // only after the host authorizes the exact identity again.
      const data = verified().then((id) => new Blob([id], { type: "text/plain" }));
      // If the browser rejects the clipboard request synchronously it never
      // observes this deferred value. Keep its rejection handled either way.
      void data.catch(() => {});
      const item = new ClipboardItem({ "text/plain": data });
      await navigator.clipboard.write([item]);
    } else {
      await navigator.clipboard.writeText(await verified());
    }
    if (active()) notify({ message: "Session ID copied." });
  } catch {
    if (active()) notify({ message: "Couldn't copy this agent's session ID.", tone: "error" });
  }
}
