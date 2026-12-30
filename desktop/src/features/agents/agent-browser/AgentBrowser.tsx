import { invoke } from "@tauri-apps/api/core";
import {
  Copy,
  Globe,
  Hand,
  LockKeyhole,
  MoreHorizontal,
  PictureInPicture2,
  ScrollText,
  ShieldAlert,
} from "lucide-react";
import { useState } from "react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  Input,
  MenuItem,
  MenuTrigger,
  notify,
  OverflowFadeText,
  Text,
} from "@misty/ui";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { BrowserLog } from "@/features/agents/browser-log/BrowserLog";
import {
  closeBrowserLog,
  openBrowserLog,
  useBrowserLog,
} from "@/features/agents/browser-log/browser_log_store";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { isChatPage } from "@/features/agents/tabs/agent_tab_records";
import { BrowserNavigationButtons, SignInsButton } from "@/features/browser";
import { searchEngine, webAddress } from "@/features/browser/web_address";
import { AgentBrowserStage } from "./AgentBrowserStage";
import { AgentViewSwitcher } from "./AgentViewSwitcher";
import { useAgentBrowser } from "./agent_browser_store";
import { useAgentBrowserPip } from "./agent_browser_pip_store";
import { hostAddress } from "./host_address";

/** The pages a chat's agents have open, with the page held while an agent drives it. */
export function AgentBrowser({ conversationId }: { conversationId: string }) {
  const chat = useAgentBrowser((state) => state.chats[conversationId]);
  const tabs = useAgentBrowser((state) => state.tabs);
  const log = useBrowserLog((state) => state.chats[conversationId]);
  const [heldRun, setHeldRun] = useState<string>();
  const [editingAddress, setEditingAddress] = useState(false);
  const [addressDraft, setAddressDraft] = useState("");
  const view = chat?.views.find((item) => item.id === chat.shownView) ?? chat?.views[0];
  const shown = view && view.tabs.includes(view.shownScope) ? tabs[view.shownScope] : undefined;

  if (log)
    return (
      <section
        className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 p-1.5"
        aria-label="Browser log"
      >
        <div className="flex min-w-0 shrink-0 items-center gap-1">
          <Button variant="quiet" icon={Globe} onClick={() => closeBrowserLog(conversationId)}>
            Back to the browser
          </Button>
        </div>
        <BrowserLog key={log.runId} runId={log.runId} callId={log.callId} openedAt={log.openedAt} />
      </section>
    );
  if (!chat || !view || !shown) return null;

  const page = shown.viewId;
  const runId = agentTab(view.shownScope)?.runId;
  const working = view.status === "working";
  const takenOver = working && Boolean(runId) && heldRun === runId;
  const locked = working && !takenOver;
  const run = (command: string) => {
    if (!locked && page) void invoke(command, { request: { id: page } }).catch(() => undefined);
  };
  const takeOver = async () => {
    if (runId && (await aiSurfaceAPI.pauseInvocation(runId).catch(() => false))) setHeldRun(runId);
    else notify({ message: "Couldn't take over the page. Try again.", tone: "error" });
  };
  const handBack = async () => {
    if (runId && (await aiSurfaceAPI.resumeInvocation(runId).catch(() => false)))
      setHeldRun(undefined);
    else notify({ message: "Couldn't hand the page back to the agent. Try again.", tone: "error" });
  };
  const go = (value: string) => {
    const next = webAddress(value, searchEngine());
    setEditingAddress(false);
    if (!next) return;
    if (!page) return;
    void invoke("browser_webview_navigate", { request: { id: page, url: next } }).catch(
      () => undefined,
    );
  };
  const Lock = shown.url.startsWith("https:") ? LockKeyhole : ShieldAlert;

  return (
    <section
      data-browser-shortcuts={page}
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      aria-label="Agent browser"
    >
      <AgentViewSwitcher chat={chat} />
      <FramedBar
        size="tools"
        start={
          <>
            <BrowserNavigationButtons
              pageId={page}
              canGoBack={!locked && Boolean(page)}
              canGoForward={!locked && Boolean(page)}
              showStop={!locked && Boolean(shown.loading)}
              reloadDisabled={locked || !page}
              onTravel={(direction) =>
                run(direction < 0 ? "browser_webview_back" : "browser_webview_forward")
              }
              onStop={() => run("browser_webview_stop")}
              onReload={() => run("browser_webview_reload")}
            />
            {!locked ? (
              <form
                className="flex h-8 min-w-0 flex-1 items-center gap-2 rounded-md bg-surface-subtle px-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  go(addressDraft);
                }}
              >
                <Text bare tone="muted" className="flex flex-none">
                  <Lock aria-hidden className="size-3.5" />
                </Text>
                <Input
                  variant="bare"
                  type="text"
                  aria-label="Page address"
                  placeholder="Search or enter website"
                  value={editingAddress ? addressDraft : shown.url ? hostAddress(shown.url) : ""}
                  onFocus={() => {
                    setAddressDraft(shown.url ?? "");
                    setEditingAddress(true);
                  }}
                  onBlur={() => setEditingAddress(false)}
                  onChange={(event) => setAddressDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape") {
                      setEditingAddress(false);
                      event.currentTarget.blur();
                    }
                  }}
                  className="flex-1"
                />
              </form>
            ) : shown.url ? (
              <Text
                as="div"
                bare
                size="control"
                tone="muted"
                role="status"
                aria-label="Page address"
                className="flex h-8 min-w-0 flex-1 items-center gap-2 rounded-md bg-surface-subtle px-2"
              >
                <Lock aria-hidden className="size-3.5 flex-none" />
                <OverflowFadeText>{hostAddress(shown.url)}</OverflowFadeText>
              </Text>
            ) : null}
          </>
        }
      >
        {locked && runId ? (
          <IconButton label="Take over" onClick={() => void takeOver()}>
            <Hand />
          </IconButton>
        ) : null}
        {takenOver ? (
          <Button variant="primary" onClick={() => void handBack()}>
            Resume
          </Button>
        ) : null}
        {page ? (
          <IconButton
            label="Float in Picture-in-Picture"
            onClick={() =>
              useAgentBrowserPip.getState().open({
                conversationId,
                scope: view.shownScope,
                viewId: page,
                url: shown.url,
                title: shown.title,
                runId,
              })
            }
          >
            <PictureInPicture2 />
          </IconButton>
        ) : null}
        {isChatPage(view.shownScope) ? null : <SignInsButton />}
        <DropdownMenu>
          <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
          <DropdownMenuContent align="end">
            <MenuItem
              icon={Copy}
              label="Copy page address"
              disabled={!shown.url}
              onSelect={() =>
                void navigator.clipboard
                  .writeText(shown.url)
                  .catch(() => notify({ message: "Couldn’t copy the address.", tone: "error" }))
              }
            />
            {runId ? (
              <MenuItem
                icon={ScrollText}
                label="Browser log"
                onSelect={() => openBrowserLog(chat.conversationId, runId)}
              />
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      </FramedBar>
      <AgentBrowserStage
        scopeId={view.shownScope}
        locked={locked}
        picture={view.picture}
        runId={runId}
      />
    </section>
  );
}
