import { getCurrentWebview } from "@tauri-apps/api/webview";
import { setBrowserRuntimeKeepLive } from "@app/windows";
import {
  browserTabActed,
  updateBrowserTab,
  useAgentBrowser,
  viewOfTab,
} from "@features/agents/agent-browser/agentBrowserStore";
import { useAgentBrowserPip } from "@features/agents/agent-browser/agentBrowserPipStore";
import { revealAgentPage } from "@features/agents/agent-browser/revealAgentPage";
import { chatKey } from "@features/agents/conversations/state/draftChat";
import { watchAllRunEvents } from "@features/agents/runs/local-run/localRunEvents";
import { useSessionRegistry } from "@features/agents/sessions";
import { hasTauriInternals } from "@shared/platform/tauri";
import { isChatPage } from "./agentTabRecords";
import {
  agentTab,
  agentTabsForRun,
  closeAgentTab,
  forgetAgentTab,
  noteAgentTabJob,
  sleepTaskTabs,
  trackAgentTab,
} from "./agentTabs";

/** What the browser says about a page an agent works on for one chat. */
export type ChatPageChange =
  | {
      change: "opened";
      tabId: string;
      viewId: string;
      conversationId: string;
      runId: string;
      url: string;
    }
  | { change: "acting"; tabId: string; runId: string; busy: boolean }
  | { change: "closed"; tabId: string };

const taskOf = (conversationId: string) => `chat:${conversationId}`;

export function noteChatPage(page: ChatPageChange) {
  if (page.change === "closed") {
    const pip = useAgentBrowserPip.getState();
    if (pip.target?.scope === page.tabId) pip.close();
    return forgetAgentTab(page.tabId);
  }
  if (page.change === "acting") return noteAgentTabJob(page.tabId, page.runId, page.busy);
  noteOpened(page);
  const { tabId: scope, viewId, runId, url, conversationId } = page;
  revealAgentPage({ conversationId: chatKey(conversationId), scope, viewId, url, runId });
}

function noteOpened(page: Extract<ChatPageChange, { change: "opened" }>) {
  const { tabId: scopeId, viewId, runId, url } = page;
  const known = agentTab(scopeId);
  if (!known || !viewOfTab(scopeId)) {
    const taskId = taskOf(page.conversationId);
    trackAgentTab({
      scopeId,
      viewId,
      taskId,
      runId,
      url,
      conversationId: chatKey(page.conversationId),
      view: { id: taskId, label: "Main" },
    });
    return;
  }
  // It slept, and the agent woke it for its next step.
  known.viewId = viewId;
  known.runId = runId;
  known.lastUsed = Date.now();
  setBrowserRuntimeKeepLive(viewId, true);
  updateBrowserTab(scopeId, { viewId, url });
  browserTabActed(scopeId);
}

/** The run is over, so the person can use the pages. They stay for the chat's next message. */
function runEnded(runId: string) {
  const tasks = new Set(
    agentTabsForRun(runId)
      .filter((tab) => isChatPage(tab.scopeId))
      .map((tab) => tab.taskId),
  );
  for (const task of tasks) void sleepTaskTabs(task);
}

export async function closeChatPages(conversationId: string) {
  const chat = useAgentBrowser.getState().chats[chatKey(conversationId)];
  const scopes = chat?.views.flatMap((view) => view.tabs).filter(isChatPage) ?? [];
  await Promise.allSettled(scopes.map((scope) => closeAgentTab(scope)));
}

const ended = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

/** Keeps the pages agents open for this window's chats in the strip of tabs beside each chat. */
export function followChatPages(): () => void {
  if (!hasTauriInternals()) return () => undefined;
  const listener = getCurrentWebview().listen<ChatPageChange>(
    "misty://agent-chat-page",
    ({ payload }) => noteChatPage(payload),
  );
  const stopRuns = watchAllRunEvents((runId, event) => {
    if (ended.has(event.type)) runEnded(runId);
  });
  // A chat that is archived or deleted, here or on another device, takes its pages with it.
  const stopChats = useSessionRegistry.subscribe((now, before) => {
    if (now.sessionsById === before.sessionsById) return;
    for (const id of Object.keys(useAgentBrowser.getState().chats))
      if (now.sessionsById[id]?.archived && !before.sessionsById[id]?.archived)
        void closeChatPages(id);
  });
  return () => {
    void listener.then((stop) => stop());
    stopRuns();
    stopChats();
  };
}
