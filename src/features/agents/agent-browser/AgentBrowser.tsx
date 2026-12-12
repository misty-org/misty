import { invoke } from "@tauri-apps/api/core";
import { Globe, Hand, MoreHorizontal, PictureInPicture2, Plus, ScrollText } from "lucide-react";
import { useState } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { BrowserNavigationButtons } from "@/features/browser";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FramedBar,
  IconButton,
  Input,
  MenuItem,
  MenuTrigger,
  notify,
} from "@misty/ui";
import { AgentBrowserStage } from "./AgentBrowserStage";
import { newBrowserPage } from "./AgentBrowserTabs";
import { AgentViewSwitcher } from "./AgentViewSwitcher";
import { browserAddress } from "@/features/agents/context-panel/browser_address";
import { hostAddress } from "./host_address";
import { navigateShownTab, toggleChatBrowser } from "@/features/agents/tabs/agent_person_tabs";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { detachAgentBrowser, useAgentBrowser } from "./agent_browser_store";
import { BrowserLog } from "@/features/agents/browser-log/BrowserLog";
import {
  closeBrowserLog,
  openBrowserLog,
  useBrowserLog,
} from "@/features/agents/browser-log/browser_log_store";

export function AgentBrowser({ conversationId }: { conversationId?: string }) {
  const chat = useAgentBrowser((state) =>
    conversationId ? state.chats[conversationId] : undefined,
  );
  const tabs = useAgentBrowser((state) => state.tabs);
  const [heldRun, setHeldRun] = useState<string>();
  const view = chat?.views.find((item) => item.id === chat.shownView) ?? chat?.views[0];
  const shown = view ? tabs[view.shownScope] : undefined;
  const log = useBrowserLog((state) => (conversationId ? state.chats[conversationId] : undefined));
  if (log && conversationId) {
    return (
      <section
        className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 p-1.5"
        aria-label="Browser log"
      >
        {view ? (
          <div className="flex min-w-0 shrink-0 items-center gap-1">
            <Button variant="quiet" icon={Globe} onClick={() => closeBrowserLog(conversationId)}>
              Back to the page
            </Button>
          </div>
        ) : null}
        <BrowserLog key={log.runId} runId={log.runId} callId={log.callId} openedAt={log.openedAt} />
      </section>
    );
  }
  if (!chat?.expanded || chat.hidden || !view)
    return (
      <EmptyState
        title="The pages the agent opens show here"
        action={
          conversationId
            ? { label: "New tab", onClick: () => toggleChatBrowser(conversationId) }
            : undefined
        }
      />
    );
  const runId = agentTab(view.shownScope)?.runId;
  const working = view.status === "working";
  const takenOver = working && Boolean(runId) && heldRun === runId;
  const locked = working && !takenOver;
  const page = shown?.viewId ?? "";
  const blank = Boolean(agentTab(view.shownScope)?.byPerson && !shown?.url);
  const hold = async (takeOver: boolean) => {
    if (!runId) return;
    if (!takeOver) {
      if (await aiSurfaceAPI.resumeInvocation(runId).catch(() => false)) setHeldRun(undefined);
      else
        notify({ message: "Couldn't hand the page back to the agent. Try again.", tone: "error" });
      return;
    }
    if (await aiSurfaceAPI.pauseInvocation(runId).catch(() => false)) setHeldRun(runId);
    else notify({ message: "Couldn't take over the page. Try again.", tone: "error" });
  };
  const run = (command: string) => {
    if (page) void invoke(command, { request: { id: page } }).catch(() => undefined);
  };
  const head = (
    <>
      <BrowserNavigationButtons
        canGoBack={!locked && Boolean(page)}
        canGoForward={!locked && Boolean(page)}
        showStop={!locked && Boolean(shown?.loading)}
        reloadDisabled={locked || !page}
        onTravel={(direction) =>
          run(direction < 0 ? "browser_webview_back" : "browser_webview_forward")
        }
        onStop={() => run("browser_webview_stop")}
        onReload={() => run("browser_webview_reload")}
      />
    </>
  );
  const hands = (
    <>
      {working && runId && !takenOver && (
        <IconButton label="Take over" onClick={() => void hold(true)}>
          <Hand />
        </IconButton>
      )}
      {takenOver && (
        <Button variant="primary" onClick={() => void hold(false)}>
          Resume
        </Button>
      )}
    </>
  );
  const address = (
    <AddressField
      key={view.shownScope}
      url={shown?.url ?? ""}
      autoFocus={blank}
      disabled={locked}
      onGo={(url) => void navigateShownTab(view.shownScope, url)}
    />
  );
  const foot = (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="More browser actions" />
      <DropdownMenuContent align="end">
        <MenuItem
          icon={Plus}
          label="New tab"
          onSelect={() => newBrowserPage(chat.conversationId, view)}
        />
        {runId ? (
          <MenuItem
            icon={ScrollText}
            label="Browser log"
            onSelect={() => openBrowserLog(chat.conversationId, runId)}
          />
        ) : null}
        <MenuItem
          icon={PictureInPicture2}
          label="Shrink to a picture"
          onSelect={() => detachAgentBrowser(chat.conversationId)}
        />
      </DropdownMenuContent>
    </DropdownMenu>
  );
  return (
    <section
      className="flex min-h-0 min-w-0 flex-1 flex-col [--shell-tab-height:calc(var(--spacing)*7.5)] [--window-chrome-left:0px]"
      aria-label="Agent browser"
    >
      <AgentViewSwitcher chat={chat} />
      <FramedBar
        size="tools"
        className="gap-1.5 px-2"
        start={
          <>
            {head}
            {address}
          </>
        }
      >
        {hands}
        {foot}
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

function AddressField(props: {
  url: string;
  autoFocus: boolean;
  disabled: boolean;
  onGo(url: string): void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const atRest = props.url ? hostAddress(props.url) : "";
  return (
    <Input
      autoFocus={props.autoFocus}
      disabled={props.disabled}
      value={draft ?? atRest}
      placeholder="Search or enter URL"
      aria-label="Page address"
      variant="address"
      spellCheck={false}
      autoCapitalize="off"
      autoCorrect="off"
      className="min-w-0 flex-1 px-2.5 text-control"
      onFocus={(event) => {
        setDraft(props.url);
        const field = event.currentTarget;
        requestAnimationFrame(() => field.select());
      }}
      onBlur={() => setDraft(null)}
      onChange={(event) => setDraft(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.currentTarget.blur();
          return;
        }
        if (event.key !== "Enter") return;
        const url = browserAddress(event.currentTarget.value);
        if (!url) return;
        props.onGo(url);
        event.currentTarget.blur();
      }}
    />
  );
}
