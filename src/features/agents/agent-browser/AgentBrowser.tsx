import { invoke } from "@tauri-apps/api/core";
import {
  Copy,
  ExternalLink,
  Globe,
  Hand,
  History,
  MoreHorizontal,
  PictureInPicture2,
  RotateCcw,
  Plus,
  ScrollText,
  Search,
  Settings,
  UserRound,
} from "lucide-react";
import { useRef, useState } from "react";
import { desktopOs } from "@/shared/platform/desktop_os";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { useBrowserWait } from "@/features/browser/use_browser_wait";
import { useBrowserFind } from "@/features/browser/use_browser_find";
import { useBrowserDisplay, openBrowserSettings } from "@/features/browser/use_browser_display";
import { browserSearchEngine, browserSearchName } from "@/features/browser/browser_search";
import { booleanSetting, stringSetting } from "@/features/settings/settings_values";
import { BrowserNavigationButtons } from "@/features/browser";
import { BrowserExtensionActions } from "./BrowserExtensionActions";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FramedBar,
  IconButton,
  BrowserAddressField,
  BrowserFind,
  BrowserElementPicker,
  BrowserPickMenu,
  BrowserDisplayActions,
  BrowserLoadStatus,
  BrowserPageIdentity,
  BrowserNewTab,
  type BrowserAddressHandle,
  MenuItem,
  MenuTrigger,
  notify,
} from "@misty/ui";
import { AgentBrowserStage } from "./AgentBrowserStage";
import { canSelectProfile, PrivateBrowserProfiles } from "./PrivateBrowserProfiles";
import { NamedBrowserProfileMenu } from "./NamedBrowserProfileMenu";
import { sendPickedElementToChat } from "./browser_chat_bridge";
import { newBrowserPage } from "./AgentBrowserTabs";
import { AgentViewSwitcher } from "./AgentViewSwitcher";
import { browserAddress } from "@/features/agents/context-panel/browser_address";
import { hostAddress } from "./host_address";
import { navigateShownTab, openChatBrowser } from "@/features/agents/tabs/agent_person_tabs";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { detachAgentBrowser, showViewTab, useAgentBrowser } from "./agent_browser_store";
import { useBrowserPicker } from "./use_browser_picker";
import { useShortcutLabel } from "@/features/shortcuts";
import { useReopenBrowserTab } from "./reopen_browser_tab";
import { useBrowserCommands } from "./use_browser_commands";
import { useBrowserRecents } from "./use_browser_recents";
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
  const [manager, setManager] = useState<string>();
  const view = chat?.views.find((item) => item.id === chat.shownView) ?? chat?.views[0];
  const shown = view && view.tabs.includes(view.shownScope) ? tabs[view.shownScope] : undefined;
  const log = useBrowserLog((state) => (conversationId ? state.chats[conversationId] : undefined));
  const section = useRef<HTMLElement>(null);
  const field = useRef<BrowserAddressHandle>(null);
  const menuFocus = useRef<"find" | "history" | { page: string; mode: "copy" | "annotate" } | null>(
    null,
  );
  const selectedTab = view ? agentTab(view.shownScope) : undefined;
  const runId = selectedTab?.runId;
  const working = view?.status === "working";
  const takenOver = working && Boolean(runId) && heldRun === runId;
  const page = shown?.viewId ?? "";
  const recents = useBrowserRecents(
    conversationId,
    view,
    Boolean(chat?.expanded && !chat.hidden && !log && (!working || takenOver)),
  );
  const profile = shown?.privateProfile;
  const mismatched =
    !!profile && (profile.scope !== recents.session || !!view?.taskId || !!runId || working);
  const locked = (working && !takenOver) || mismatched;
  const canChoose = !mismatched && desktopOs() === "macos" && canSelectProfile(view, shown);
  const profileKey =
    canChoose && chat?.expanded && !chat.hidden && !log
      ? JSON.stringify([recents.owner, view?.shownScope, page])
      : undefined;
  if (manager && manager !== profileKey) setManager(undefined);
  const waiting = useBrowserWait(
    recents.owner,
    page,
    shown?.url ?? "",
    Boolean(
      !mismatched &&
      chat?.expanded &&
      !chat.hidden &&
      !log &&
      view?.status === "done" &&
      shown?.loading &&
      selectedTab?.byPerson &&
      !selectedTab.busy &&
      selectedTab.viewId === page,
    ),
  );
  const display = useBrowserDisplay(
    recents.owner,
    view?.shownScope ?? "",
    profile ? "" : (shown?.url ?? ""),
  );
  const preferences = display.document ?? {};
  const engine = browserSearchEngine(
    stringSetting(preferences, "general", "browser_search_engine", "google"),
  );
  const suggestions =
    recents.keep && booleanSetting(preferences, "general", "browser_suggest_sites", false);
  const add = () => {
    if (!locked && chat && view)
      newBrowserPage(
        chat.conversationId,
        view,
        suggestions || profile ? "" : undefined,
        ...(profile ? ([profile] as const) : []),
      );
  };
  const run = (command: string) => {
    if (!locked && page) void invoke(command, { request: { id: page } }).catch(() => undefined);
  };
  const show = (scope: string) => {
    if (!locked && chat && view?.tabs.includes(scope))
      showViewTab(chat.conversationId, view.id, scope);
  };
  const find = useBrowserFind(
    recents.owner,
    page,
    Boolean(
      !mismatched &&
      chat?.expanded &&
      !chat.hidden &&
      !log &&
      !working &&
      !shown?.loading &&
      shown?.url &&
      view &&
      agentTab(view.shownScope)?.byPerson,
    ),
    view?.shownScope,
  );
  // A hard reload is restricted to the person's own tab, even on takeover.
  const hardReload =
    desktopOs() === "macos" &&
    page &&
    !locked &&
    view &&
    shown?.url &&
    selectedTab?.byPerson &&
    !selectedTab.busy &&
    selectedTab.viewId === page
      ? () => {
          const scopeId = view.shownScope;
          const tab = agentTab(scopeId);
          if (!tab?.byPerson || tab.busy || tab.viewId !== page) return;
          void invoke("browser_webview_reload", {
            request: { id: page, scopeId, bypassCache: true },
          }).catch(() => {
            if (section.current?.dataset.browserShortcuts === page)
              notify({ message: "Couldn’t reload this page from its origin.", tone: "error" });
          });
        }
      : undefined;
  const picker = useBrowserPicker({
    owner: recents.owner,
    page,
    scopeId: view?.shownScope ?? "",
    url: shown?.url ?? "",
    enabled: Boolean(
      hardReload && chat?.expanded && !chat.hidden && !log && !working && !shown?.loading,
    ),
    section,
    onSendToChat: (payload) => sendPickedElementToChat(conversationId, payload),
  });
  const reopen = useReopenBrowserTab(
    conversationId,
    view,
    recents.session,
    recents.keep && !locked && !log,
  );
  const reopenKeys = useShortcutLabel("workspace.reopen_tab");
  useBrowserCommands({
    session: recents.session,
    reopen,
    pick: picker.start,
    hardReload,
    find: find.open,
    section,
    field,
    view,
    page,
    locked,
    navigate: run,
    show,
    add,
  });
  if (mismatched)
    return <EmptyState title="This private tab belongs to another browser session." />;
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
  if (!chat?.expanded || chat.hidden || !view || !view.tabs.length || !shown)
    return (
      <EmptyState
        title="No tabs open"
        action={
          conversationId
            ? { label: "New tab", onClick: () => openChatBrowser(conversationId) }
            : undefined
        }
      />
    );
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
  const head = (
    <>
      <BrowserNavigationButtons
        pageId={page}
        onHardReload={hardReload}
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
  const submit = (value: string, newTab = false) => {
    if (locked) return;
    const url = browserAddress(value, engine);
    if (!url) {
      if (value.trim()) notify({ message: "Enter a valid web address.", tone: "error" });
      return;
    }
    if (newTab)
      newBrowserPage(chat.conversationId, view, url, ...(profile ? ([profile] as const) : []));
    else
      void Promise.resolve(navigateShownTab(view.shownScope, url)).then((ok) => {
        if (ok === false && section.current?.isConnected)
          notify({ message: "Couldn’t open that page.", tone: "error" });
      });
  };
  const address = (
    <BrowserAddressField
      key={JSON.stringify([recents.owner, view.shownScope, locked])}
      ref={field}
      url={shown?.url ?? ""}
      display={shown?.url ? hostAddress(shown.url) : ""}
      autoFocus={blank}
      disabled={locked}
      entries={recents.entries}
      historyTools={recents.historyTools}
      onRemove={recents.remove}
      onClear={recents.clear}
      onSwitch={show}
      onSubmit={submit}
    />
  );
  const foot = (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="More browser actions" />
      <DropdownMenuContent
        align="end"
        onCloseAutoFocus={(event) => {
          const target = menuFocus.current;
          menuFocus.current = null;
          if (!target) return;
          event.preventDefault();
          if (target === "find") find.open?.();
          else if (target === "history") field.current?.focus(true);
          else if (target.page === page) picker.start?.(target.mode);
        }}
      >
        <BrowserPageIdentity
          profile={shown?.namedProfile ? shown.namedProfile.name : recents.profileName}
          privateName={profile?.name}
        />
        {profileKey && (
          <MenuItem
            icon={UserRound}
            label="Private profiles"
            onSelect={() => setManager(profileKey)}
          />
        )}
        <NamedBrowserProfileMenu view={view} page={shown} />
        <MenuItem
          icon={Plus}
          label={profile ? "New tab in " + profile.name : "New tab"}
          disabled={locked}
          onSelect={add}
        />
        {reopen && (
          <MenuItem
            icon={RotateCcw}
            label="Reopen closed tab"
            shortcut={reopenKeys}
            onSelect={() => void reopen()}
          />
        )}
        <MenuItem
          icon={History}
          label="Browser history"
          disabled={locked || !!profile}
          onSelect={() => {
            menuFocus.current = "history";
          }}
        />
        {find.open && (
          <MenuItem
            icon={Search}
            label="Find in page"
            onSelect={() => {
              menuFocus.current = "find";
            }}
          />
        )}
        {picker.start && (
          <BrowserPickMenu
            onStart={(mode) => {
              menuFocus.current = { mode, page };
            }}
          />
        )}
        {shown?.url && /^https?:\/\//i.test(shown.url) && (
          <>
            <MenuItem
              icon={Copy}
              label="Copy page address"
              onSelect={async () => {
                try {
                  await navigator.clipboard.writeText(shown.url);
                } catch {
                  notify({ message: "Couldn’t copy the address.", tone: "error" });
                }
              }}
            />
            <MenuItem
              icon={ExternalLink}
              label="Open in default browser"
              onSelect={() => {
                void openSystemExternalLink(shown.url).catch(() =>
                  notify({ message: "Couldn’t open the default browser.", tone: "error" }),
                );
              }}
            />
          </>
        )}
        {!working && agentTab(view.shownScope)?.byPerson && display.site ? (
          <BrowserDisplayActions {...display.controls} />
        ) : (
          <MenuItem icon={Settings} label="Browser settings" onSelect={openBrowserSettings} />
        )}
        {runId ? (
          <MenuItem
            icon={ScrollText}
            label="Browser log"
            onSelect={() => openBrowserLog(chat.conversationId, runId)}
          />
        ) : null}
        {!profile && (
          <MenuItem
            icon={PictureInPicture2}
            label="Shrink to a picture"
            onSelect={() => detachAgentBrowser(chat.conversationId)}
          />
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
  return (
    <section
      ref={section}
      data-browser-shortcuts={page}
      className="flex min-h-0 min-w-0 flex-1 flex-col [--shell-tab-height:calc(var(--spacing)*7.5)] [--window-chrome-left:0px]"
      aria-label="Browser"
    >
      <AgentViewSwitcher chat={chat} />
      {profileKey && manager === profileKey && (
        <PrivateBrowserProfiles
          key={profileKey}
          scope={recents.session}
          conversation={chat.conversationId}
          view={view}
          page={shown}
          onClose={() => setManager(undefined)}
        />
      )}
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
        <BrowserExtensionActions isPrivate={Boolean(profile)} />
        {hands}
        {foot}
      </FramedBar>
      {waiting && (
        <BrowserLoadStatus host={waiting} onReload={() => run("browser_webview_reload")} />
      )}
      {find.panel && <BrowserFind {...find.panel} />}
      {picker.panel && <BrowserElementPicker key={picker.token} {...picker.panel} />}
      <AgentBrowserStage
        scopeId={view.shownScope}
        presentation={!working && display.site ? display.presentation : undefined}
        newTab={
          blank && !locked ? (
            <BrowserNewTab
              engine={browserSearchName(engine)}
              sites={suggestions ? recents.sites : []}
              onRemove={recents.removeSite}
              onUndo={suggestions ? recents.undo : undefined}
              onOpen={(url) => submit(url)}
              onHistory={recents.keep ? () => field.current?.focus(true) : undefined}
              onSettings={openBrowserSettings}
            />
          ) : undefined
        }
        locked={locked}
        picture={profile ? undefined : view.picture}
        runId={runId}
      />
    </section>
  );
}
