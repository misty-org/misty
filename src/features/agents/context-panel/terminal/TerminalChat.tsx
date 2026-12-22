// Adapted from Orca's use-terminal-pane-chat-projection and native-chat-leaf-routing.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { TerminalChatView, TerminalViewSwitch, type TerminalPresentation } from "@misty/ui";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { terminalAPI, type TerminalChat, type TerminalState } from "./terminal_api";
import { useTerminalLive, useTerminalPresentation, choosePresentation } from "./terminal_live";
import { clearPaneTitle, copySessionId } from "./shell_identity";

const names: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  gemini: "Gemini CLI",
  agy: "Antigravity",
  grok: "Grok",
};

interface Snapshot {
  scope: string;
  owner: TerminalState;
  chat: TerminalChat;
}

// Project only the actively focused leaf. Tab titles and sibling agents are never evidence.
// Native checks its foreground session, linked folder and local saved chat on each refresh.
export function useTerminalChat(
  scope: string,
  pane?: { focusedId: string; folder: string; embedded?: boolean },
) {
  const id = pane?.focusedId;
  const linked = Boolean(pane?.folder);
  const live = useTerminalLive((s) => (id ? s.byId[id] : undefined));
  const saved = useTerminalPresentation((state) => (id ? state[id] : undefined));
  const [snapshots, setSnapshots] = useState<Record<string, Snapshot>>({});
  const snapshot = id ? snapshots[id] : undefined;
  const keep = (key: string, next: Snapshot | undefined) =>
    setSnapshots((all) => {
      if (!next && !all[key]) return all;
      const { [key]: _old, ...rest } = all;
      return next ? { ...rest, [key]: next } : rest;
    });
  const supported = Boolean(live?.agent && Object.hasOwn(names, live.agent));
  const blocked = live?.state === "blocked";
  const available = linked && supported && !blocked && live?.state !== "unknown";
  const match =
    available &&
    live &&
    snapshot?.scope === scope &&
    snapshot.owner.id === live.id &&
    snapshot.chat.engine === live.agent
      ? snapshot.chat
      : undefined;
  const preferred =
    saved?.scope === scope && (!saved.agent || saved.agent === live?.agent) ? saved.mode : "auto";
  const mode = preferred === "chat" && !match ? "auto" : preferred;
  const choose = (next: TerminalPresentation) => {
    if (id) choosePresentation(scope, id, live, next);
  };

  useEffect(() => {
    if (!available || !live || live.id !== id) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const refresh = async () => {
      const chat = await terminalAPI.chat(scope, live.id).catch(() => null);
      if (disposed) return;
      const verified = chat && chat.engine === live.agent && chat.messages.length;
      keep(live.id, verified && chat ? { scope, owner: live, chat } : undefined);
      if (!verified) {
        const previous = useTerminalPresentation.getState()[live.id];
        if (previous?.scope === scope && previous.mode === "chat")
          choosePresentation(scope, live.id, live, "auto");
      }
      timer = setTimeout(refresh, 3000);
    };
    void refresh();
    return () => {
      disposed = true;
      clearTimeout(timer);
    };
  }, [scope, id, available, live]);

  const reason = !linked
    ? "Open a linked project to view an agent chat."
    : blocked
      ? "Answer the prompt in the terminal first."
      : !match
        ? "Chat requires a matching local agent session saved in this Space."
        : undefined;
  // Workspace layouts select the presentation in Settings. The floating
  // terminal keeps its own per-pane presentation preferences.
  const show =
    match && (pane?.embedded || mode === "chat" || (mode === "auto" && live?.state === "idle"));
  const verified = useRef<TerminalChat | undefined>(undefined);
  useLayoutEffect(() => {
    verified.current = match;
    return () => {
      verified.current = undefined;
    };
  }, [match, id, scope]);
  const sessionId = match?.sessionId;
  const current = () => verified.current === match;

  return {
    actions: {
      clearTitle: id && live?.customLabel ? () => clearPaneTitle(scope, id) : undefined,
      showingChat: Boolean(show),
      toggleNativeChat: match
        ? () => {
            if (current()) choose(show ? "terminal" : "chat");
          }
        : undefined,
      copySessionId:
        sessionId && live ? () => void copySessionId(scope, live, sessionId, current) : undefined,
    },
    control: <TerminalViewSwitch value={mode} onChange={choose} unavailable={reason} />,
    view: show ? (
      <TerminalChatView
        embedded={pane?.embedded}
        title={match.title}
        agent={names[match.engine]!}
        messages={match.messages}
        onTerminal={() => choose("terminal")}
      />
    ) : null,
  };
}
