import {
  chatToolInfo,
  sidePanelShown,
  sidePanelTabs,
  useAgentBrowser,
  useSidePanel,
  type ChatPane,
} from "@features/agents";
import { useAgentPages, useBrowserTabs } from "@features/browser";
import type { BuildThread } from "@features/build/buildThreads";
import { useFileTarget } from "@features/build/workspaces/files";
import { readWorkspaceShells } from "@features/build/workspaces/workspaceTerminals";
import { swarmOf } from "@misty/agent-kit/build/swarms";
import { useAskedChanges } from "@shared/lib/askedChanges";
import { browserAvailable } from "@shared/platform/os";
import { showThread, text, threadInFront, threadOf } from "./askedChat";
import { openTerminal } from "./terminalTools";
import type { Here, WindowTools } from "./windowTools";

const panel = () => useSidePanel.getState();

/** The toolkit beside the chat in front. All chats of a window share its panes. */
export function toolkitNow() {
  const state = panel();
  const { tabs, activeTabId } = sidePanelTabs(state);
  const shown = sidePanelShown(state) && tabs.length > 0;
  return {
    shown,
    overviewShown: state.activity,
    panes: tabs.map(({ id, pane }) => ({
      paneId: id,
      kind: pane,
      name: chatToolInfo[pane].name,
      inFront: shown && id === activeTabId,
    })),
  };
}

const siteOf = (url: string) => (URL.canParse(url) ? new URL(url).hostname : "");

/** The owner's own page. Only its name and site: an address can hold a sign-in's secrets. */
function ownPage() {
  const { tabs, active } = useBrowserTabs.getState();
  const tab = tabs.find(({ id }) => id === active);
  if (!tab) return { openedBy: "owner", title: null, note: "No webpage is open there." };
  if (tab.private)
    return {
      openedBy: "owner",
      title: null,
      note: "A private tab, which its owner keeps to themselves.",
    };
  const site = siteOf(tab.url);
  return { openedBy: "owner", title: tab.name || tab.title || site, site };
}

/** The page of a chat's agents that its toolkit shows in place of the owner's. */
function agentPage(chat: string) {
  const { chats, tabs } = useAgentBrowser.getState();
  const pages = chats[chat];
  const view = pages?.expanded && pages.views.find(({ id }) => id === pages.shownView);
  const tab = view && tabs[view.shownScope];
  return tab
    ? { openedBy: "agent", title: tab.title, site: siteOf(tab.url), tabId: tab.scopeId }
    : undefined;
}

/** The webpages on screen in Misty, and whether each is on the Browser page or beside a chat. */
export function webpagesInFront(thread: BuildThread | undefined) {
  const onScreen: Record<string, unknown>[] = [];
  const browser = useAgentPages.getState();
  if (browser.onScreen)
    onScreen.push({
      where: "Browser page",
      ...(browser.open
        ? {
            openedBy: "agent",
            title: browser.open.title,
            site: browser.open.site,
            tabId: browser.open.tabId,
          }
        : ownPage()),
    });
  if (thread && toolkitNow().panes.some(({ kind, inFront }) => kind === "browser" && inFront))
    onScreen.push({
      where: "toolkit beside the chat",
      threadId: thread.id,
      ...(agentPage(thread.id) ?? ownPage()),
    });
  return onScreen;
}

/** The chat whose toolkit a call is about. Only the one in front has a toolkit on screen. */
async function chatWithToolkit(input: Record<string, unknown>, here: Here, show: boolean) {
  const thread = await threadOf(input, here);
  if (threadInFront(here.buildScope)?.id === thread.id) return thread;
  if (!show)
    throw new Error(
      `"${thread.title}" is not in front, and the toolkit belongs to the chat in front. Ask with show true to bring it there.`,
    );
  showThread(thread, here.buildScope);
  return thread;
}

/** A file's path inside the chat's folder. */
export function pathIn(root: string, asked: string): string {
  const path = asked.replaceAll("\\", "/");
  const folder = `${root.replaceAll("\\", "/").replace(/\/+$/, "")}/`;
  const inside = path.startsWith(folder) ? path.slice(folder.length) : path.replace(/^\.\//, "");
  if (!inside || /^(\/|~|[a-z]:\/)/i.test(inside) || inside.split("/").includes(".."))
    throw new Error(`"${asked}" is not in this chat's folder. The toolkit shows files of ${root}.`);
  return inside;
}

const WAIT_FOR_CHAT = 5_000;

/** The chat's files, which a chat that was only now brought to the front has after a moment. */
async function filesOf(thread: BuildThread, here: Here) {
  const until = Date.now() + WAIT_FOR_CHAT;
  while (!here.cancelled()) {
    const { source } = useFileTarget.getState();
    if (source?.id === thread.id && source.scope === here.buildScope) return source;
    if (Date.now() > until) break;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error("This chat's folder isn't open beside it, so no file can be shown.");
}

function put(pane: ChatPane, show: boolean) {
  if (!show) return panel().add(pane);
  panel().open(pane);
  return sidePanelTabs(panel()).activeTabId;
}

function paneAt(value: unknown) {
  const id = text(value);
  const tab = sidePanelTabs(panel()).tabs.find((item) => item.id === id);
  if (!tab) throw new Error(`The toolkit has no pane "${id}". Ask toolkit_list again.`);
  return tab;
}

export const toolkitTools = {
  "toolkit.list": async (input, here) => {
    const thread = await threadOf(input, here);
    const inFront = threadInFront(here.buildScope)?.id === thread.id;
    const terminals = await readWorkspaceShells(here.buildScope, thread.id);
    return {
      threadId: thread.id,
      title: thread.title,
      chatInFront: inFront,
      ...toolkitNow(),
      ...(inFront
        ? { webpages: webpagesInFront(thread) }
        : {
            note: "This chat is not in front. The same panes open beside every chat of the window.",
          }),
      terminals: terminals.map(({ id, title }) => ({ terminalId: id, title })),
    };
  },

  "toolkit.open": async (input, here) => {
    const show = input.show === true;
    const kind = text(input.kind);
    const path = text(input.path);
    if (path && kind !== "files" && kind !== "changes")
      throw new Error("A path goes with files or changes only.");
    if (input.line !== undefined && input.line !== null && !(path && kind === "files"))
      throw new Error("A line goes with files and a path.");
    if (kind === "overview" && !show)
      throw new Error("Overview only opens in front. Ask with show true.");
    if (kind === "browser" && !browserAvailable())
      throw new Error("The browser doesn't run on this computer.");
    const thread = await chatWithToolkit(input, here, show);
    const opened = { threadId: thread.id, kind, inFront: show };
    switch (kind) {
      case "overview":
        panel().showActivity();
        return opened;
      case "files": {
        if (!path) return { ...opened, paneId: put("files", show) };
        const files = await filesOf(thread, here);
        const relative = pathIn(files.root, path);
        const line = typeof input.line === "number" ? input.line : undefined;
        files.open({ relative, line, behind: !show });
        return { ...opened, path: relative, ...(line ? { line } : {}) };
      }
      case "changes": {
        const relative = path ? pathIn(thread.checkoutPath, path) : null;
        useAskedChanges.getState().ask(thread.id, relative);
        return {
          ...opened,
          paneId: put("changes", show),
          shows: relative ?? "all changed files",
          ...(relative ? { note: "If that file has no changes, all changed files show." } : {}),
        };
      }
      case "terminal": {
        const [first] = await readWorkspaceShells(here.buildScope, thread.id);
        if (!first) return { ...opened, ...(await openTerminal(thread, here, { show })) };
        return { ...opened, paneId: put("terminal", show) };
      }
      case "swarm":
        if (!(await swarmOf(thread.id)).swarm)
          throw new Error("This chat belongs to no swarm, so there is nothing to show.");
        return { ...opened, paneId: put("swarm", show) };
      case "browser":
        return {
          ...opened,
          paneId: put("browser", show),
          note: "Webpages open in it with browser_open, and a dev server of this project with preview_open.",
        };
      default:
        return { ...opened, paneId: put(kind as ChatPane, show) };
    }
  },

  "toolkit.show": async (input, here) => {
    const { id } = paneAt(input.paneId);
    const front = threadInFront(here.buildScope);
    const thread = text(input.threadId) || !front ? await threadOf(input, here) : front;
    showThread(thread, here.buildScope);
    if (!sidePanelShown(panel())) panel().togglePanel();
    panel().selectTab(id);
    return { threadId: thread.id, ...toolkitNow() };
  },

  "toolkit.close": ({ paneId }) => {
    panel().closeTab(paneAt(paneId).id);
    return toolkitNow();
  },

  "toolkit.hide": () => {
    panel().hide();
    return toolkitNow();
  },
} satisfies WindowTools;
