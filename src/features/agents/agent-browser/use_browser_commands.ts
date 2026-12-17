// Browser-only keyboard routing adapted from Orca's browser-pane controls.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, type RefObject } from "react";
import type { BrowserAddressHandle } from "@misty/ui";
import { registerShortcutHandler, type ShortcutInvocation } from "@/features/shortcuts";
import { visibleBrowserSurface } from "@/shared/shortcuts/browser_commands";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { closeBrowserPage } from "./reopen_browser_tab";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { useAgentBrowser, type AgentBrowserView } from "./agent_browser_store";

interface Options {
  section: RefObject<HTMLElement | null>;
  field: RefObject<BrowserAddressHandle | null>;
  view?: AgentBrowserView;
  page: string;
  locked: boolean;
  find?(): void;
  hardReload?(): void;
  pick?(mode: "copy" | "annotate"): void;
  navigate(command: string): void;
  add(): void;
  reopen?(): boolean;
  session?: string;
  show(id: string): void;
}

const commands = [
  "browser.focus_address",
  "browser.history",
  "browser.find_in_page",
  "browser.hard_reload",
  "browser.grab_element",
  "browser.annotate_element",
  "navigation.back",
  "navigation.forward",
  "navigation.refresh",
  "workspace.new_tab",
  "workspace.reopen_tab",
  "workspace.next_tab",
  "workspace.previous_tab",
  "workspace.close_tab",
];
const pageCommands: Record<string, string> = {
  "navigation.back": "browser_webview_back",
  "navigation.forward": "browser_webview_forward",
  "navigation.refresh": "browser_webview_reload",
};

function ownsEvent(event: ShortcutInvocation, options: Options) {
  const host = options.section.current;
  if (!visibleBrowserSurface(host)) return false;
  if (event.browserPageId) return event.browserPageId === options.page;
  const target = event.event.target ?? document.activeElement;
  return target instanceof Node && host.contains(target);
}

export function useBrowserCommands(options: Options) {
  const latest = useRef(options);
  latest.current = options;
  useEffect(() => {
    const handle = (event: ShortcutInvocation) => {
      const current = latest.current;
      const view = current.view;
      if (!view || !ownsEvent(event, current)) return false;
      // Keep native Copy for browser text, fields, foreground documents and
      // webview events. Only the unfocused toolbar has Orca's Cmd+C gesture.
      const grab = event.command.id === "browser.grab_element";
      if (
        grab &&
        (event.browserPageId ||
          window.getSelection()?.isCollapsed === false ||
          !(event.event.target instanceof Element) ||
          !event.event.target.closest("button,[data-browser-pick-surface]"))
      )
        return false;
      // A working agent's tab is read-only until the person takes over.
      if (current.locked || event.event.isComposing) return true;
      const id = event.command.id;
      if (grab || id === "browser.annotate_element") {
        if (!current.pick || event.event.repeat) return false;
        current.pick(grab ? "copy" : "annotate");
        return true;
      }
      if (id === "browser.hard_reload") {
        if (!event.event.repeat) current.hardReload?.();
        return true;
      }
      if (
        id === "browser.focus_address" ||
        id === "browser.history" ||
        id === "browser.find_in_page"
      ) {
        const focus = () => {
          const next = latest.current;
          if (
            next.locked ||
            next.page !== current.page ||
            next.view?.shownScope !== view.shownScope ||
            !ownsEvent(event, next)
          )
            return;
          if (id === "browser.find_in_page") next.find?.();
          else next.field.current?.focus(id === "browser.history");
        };
        if (event.browserPageId && hasTauriInternals()) {
          void getCurrentWebview()
            .setFocus()
            .then(focus, () => undefined);
        } else focus();
      } else if (pageCommands[id]) current.navigate(pageCommands[id]);
      else if (id === "workspace.new_tab") current.add();
      else if (id === "workspace.reopen_tab") {
        // A stale or empty child must never fall through to reopen a
        // workspace tab on a web page's behalf.
        if (event.event.repeat) return true;
        return !!current.reopen?.() || !!event.browserPageId;
      } else if (id === "workspace.close_tab") {
        const tab = agentTab(view.shownScope);
        if (tab?.byPerson && !tab.busy && !useAgentBrowser.getState().tabs[view.shownScope]?.pinned)
          void closeBrowserPage(view.shownScope, current.session);
      } else {
        const index = view.tabs.indexOf(view.shownScope);
        if (index < 0 || view.tabs.length < 2) return false;
        const offset = id === "workspace.next_tab" ? 1 : -1;
        current.show(view.tabs[(index + offset + view.tabs.length) % view.tabs.length]!);
      }
      return true;
    };
    const remove = commands.map((id) =>
      registerShortcutHandler(id, handle, () => Boolean(latest.current.section.current), 100),
    );
    return () => remove.forEach((stop) => stop());
  }, []);
}
