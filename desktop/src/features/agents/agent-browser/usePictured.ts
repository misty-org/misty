import { useEffect, useState } from "react";
import { useAgentBrowserPip } from "./agentBrowserPipStore";
import {
  useAgentBrowser,
  usePagesLookedAt,
  type AgentBrowserChat,
  type AgentBrowserView,
} from "./agentBrowserStore";

/** How long the picture stays after the agent's last step, so its end can be seen. */
export const LINGER_MS = 4_000;

export interface PicturedTab {
  conversationId: string;
  scope: string;
  viewId: string;
  url: string;
  title: string;
  runId?: string;
  working: boolean;
}

const worksOn = (view: AgentBrowserView) =>
  view.status === "working" && view.acting && view.tabs.includes(view.acting)
    ? view.acting
    : undefined;

/** The page a chat's agents work on now. With several at work it stays with the one it showed `before`. */
export function actingPage(
  chat: AgentBrowserChat | undefined,
  before?: string,
): string | undefined {
  const working = chat?.views.filter(worksOn) ?? [];
  const same = before ? working.find((view) => view.tabs.includes(before)) : undefined;
  const latest = same ?? working.sort((a, b) => b.lastActed - a.lastActed)[0];
  return latest && worksOn(latest);
}

/**
 * The page to picture for a chat, or nothing. It comes by itself while an agent works and goes soon after. A page the
 * person `chose` shows even while nobody works on it, and goes the same way after work on it.
 */
export function usePictured(
  conversationId: string,
  chosen: string | undefined,
  /** In the small window over other apps: it goes with the agent from page to page, also to one that is on screen. */
  popped = false,
): PicturedTab | undefined {
  const chat = useAgentBrowser((state) => state.chats[conversationId]);
  const tabs = useAgentBrowser((state) => state.tabs);
  const closedRun = useAgentBrowserPip((state) => state.closed[conversationId]);
  const lookedAt = usePagesLookedAt((state) => state.scopes);
  // The page the agent worked on, and the one the person had chosen by then.
  const [kept, setKept] = useState<{ scope: string; chosen?: string }>();
  const open = (scope: string | undefined) =>
    scope && closedRun !== undefined && (tabs[scope]?.runId ?? "") === closedRun
      ? undefined
      : scope;
  const acting = open(actingPage(chat, kept?.scope));
  const awake = chosen && tabs[chosen]?.viewId ? chosen : undefined;
  const wanted = popped ? (acting ?? awake) : (awake ?? acting);
  const working = Boolean(wanted && chat?.views.some((view) => worksOn(view) === wanted));
  useEffect(() => {
    if (working && wanted) {
      setKept((last) =>
        last?.scope === wanted && last.chosen === chosen ? last : { scope: wanted, chosen },
      );
      return;
    }
    if (!kept) return;
    const timer = setTimeout(() => {
      setKept(undefined);
      // One they chose since then stays.
      if (!chosen || kept.chosen !== chosen) return;
      const pip = useAgentBrowserPip.getState();
      if (popped) pip.popIn();
      else pip.unpin(conversationId);
    }, LINGER_MS);
    return () => clearTimeout(timer);
  }, [conversationId, working, wanted, chosen, popped, kept]);
  const scope = wanted ?? open(kept?.scope);
  const tab = scope ? tabs[scope] : undefined;
  if (!scope || !tab?.viewId || (!popped && lookedAt.includes(scope))) return undefined;
  return {
    conversationId,
    scope,
    viewId: tab.viewId,
    url: tab.url,
    title: tab.title,
    runId: tab.runId || undefined,
    working,
  };
}
