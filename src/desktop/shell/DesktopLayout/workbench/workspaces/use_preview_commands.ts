// Adapted from Orca's browser-pane/host-guest/input/use-browser-page-webview-shortcuts
// and browser-pane/history/use-browser-history-shortcut. MIT, Copyright (c) 2026 Lovecast Inc.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useLayoutEffect, useRef, type RefObject } from "react";
import type { BrowserAddressHandle } from "@misty/ui";
import { registerShortcutHandler, type ShortcutInvocation } from "@/features/shortcuts";
import { visibleBrowserSurface } from "@/shared/shortcuts/browser_commands";
import { hasTauriInternals } from "@/shared/platform/tauri";

type PreviewAction =
  | "address"
  | "history"
  | "find"
  | "back"
  | "forward"
  | "reload"
  | "hardReload"
  | "nextTab"
  | "previousTab";
const bindings = new Map<string, PreviewAction>([
  ["browser.focus_address", "address"],
  ["browser.history", "history"],
  ["browser.find_in_page", "find"],
  ["navigation.refresh", "reload"],
  ["browser.hard_reload", "hardReload"],
  ["navigation.back", "back"],
  ["navigation.forward", "forward"],
  ["workspace.next_tab", "nextTab"],
  ["workspace.previous_tab", "previousTab"],
]);
const nativeActions = new Set(bindings.values());

interface Options {
  page: string;
  selected: boolean;
  presented: boolean;
  section: RefObject<HTMLDivElement | null>;
  address: RefObject<BrowserAddressHandle | null>;
  find?(): void;
  hardReload(): void;
  travel(command: string): void;
  cycle(direction: -1 | 1): boolean;
}

function run(options: Options, action: PreviewAction) {
  switch (action) {
    case "find":
      options.find?.();
      break;
    case "address":
    case "history":
      options.address.current?.focus(action === "history");
      break;
    case "previousTab":
    case "nextTab":
      if (!options.cycle(action === "nextTab" ? 1 : -1)) return false;
      options.section.current?.focus({ preventScroll: true });
      break;
    case "hardReload":
      options.hardReload();
      break;
    case "reload":
      options.travel("browser_webview_reload");
      break;
    case "back":
      options.travel("browser_webview_back");
      break;
    case "forward":
      options.travel("browser_webview_forward");
      break;
  }
  return true;
}

export function usePreviewCommands(options: Options) {
  const latest = useRef(options);
  const { page, selected } = options;
  useLayoutEffect(() => {
    latest.current = options;
  });
  useLayoutEffect(() => {
    if (!selected) return;
    let live = true;
    const ownsSurface = () => {
      const state = latest.current;
      return (
        live &&
        state.selected &&
        state.page === page &&
        visibleBrowserSurface(state.section.current)
      );
    };
    const handle = ({ command, event, browserPageId }: ShortcutInvocation) => {
      if (browserPageId || !ownsSurface()) return false;
      const target = event.target ?? document.activeElement;
      const current = latest.current;
      if (!(target instanceof Node) || !current.section.current?.contains(target)) return false;
      if (event.isComposing || event.repeat) return true;
      const action = bindings.get(command.id);
      return !!action && run(current, action);
    };
    const stops = [...bindings.keys()].map((id) =>
      registerShortcutHandler(id, handle, ownsSurface, 110),
    );

    // A private child never participates in the general forwarded-shortcut
    // channel. Only the native hook can request one of these preview actions.
    if (page && hasTauriInternals()) {
      const owner = getCurrentWebview();
      const ownsGuest = () => ownsSurface() && latest.current.presented;
      void owner
        .listen<{ id: string; action: PreviewAction }>("misty://preview-command", ({ payload }) => {
          if (payload?.id !== page || !ownsGuest() || !nativeActions.has(payload.action)) return;
          const { action } = payload;
          if (
            action === "back" ||
            action === "forward" ||
            action === "reload" ||
            action === "hardReload"
          ) {
            run(latest.current, action);
            return;
          }
          void owner.setFocus().then(
            () => {
              if (ownsGuest()) run(latest.current, action);
            },
            () => undefined,
          );
        })
        .then(
          (stop) => {
            if (live) stops.push(stop);
            else stop();
          },
          () => undefined,
        );
    }
    return () => {
      live = false;
      stops.forEach((stop) => stop());
    };
  }, [page, selected]);
}
