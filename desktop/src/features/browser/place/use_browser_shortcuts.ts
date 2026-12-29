import { useEffect, useRef, type RefObject } from "react";
import { registerShortcutHandler, type ShortcutInvocation } from "@/features/shortcuts";
import { editAddress, newTab } from "./browser_actions";
import { moveTab, neighborTab, reopenTab, showTab, useBrowserTabs } from "./browser_tabs";
import {
  closeTab,
  goBack,
  goForward,
  hardReload,
  livePage,
  reloadPage,
  toggleDevTools,
} from "./web_pages";

const state = useBrowserTabs.getState;

function slide(direction: 1 | -1) {
  const { tabs, active } = state();
  const tab = tabs.find((item) => item.id === active);
  if (!tab) return;
  const at = tabs.indexOf(tab);
  const other = tabs[at + direction];
  if (!other) return;
  moveTab(tab.id, {
    before: (direction < 0 ? other : tabs[at + 2])?.id ?? null,
    group: other.group,
  });
}

/** Tab and page shortcuts, while the keyboard is in the browser, on its tabs or on its page. */
export function useBrowserShortcuts(
  root: RefObject<HTMLElement | null>,
  open: { find(): void; history(): void },
) {
  const latest = useRef(open);
  latest.current = open;
  useEffect(() => {
    const inside = ({ event, browserPageId }: Omit<ShortcutInvocation, "command" | "scope">) =>
      browserPageId
        ? browserPageId === livePage(state().active)?.view
        : event.target instanceof Element &&
          Boolean(
            root.current?.contains(event.target) ||
            event.target.closest('[data-tab-id^="web-"], [data-browser-sidebar]'),
          );
    const onActive = (run: (id: string) => void) => () => {
      const { active } = state();
      if (active) run(active);
      return true;
    };
    const once = (run: () => void) => (event: ShortcutInvocation) => {
      if (!event.event.repeat) run();
      return true;
    };
    const step = (direction: 1 | -1) => () => {
      const next = neighborTab(direction);
      if (next) showTab(next);
      return true;
    };
    const handlers: [string, (event: ShortcutInvocation) => boolean][] = [
      ["workspace.new_tab", once(() => newTab())],
      ["workspace.close_tab", once(() => onActive(closeTab)())],
      ["workspace.reopen_tab", once(() => void reopenTab())],
      ["workspace.next_tab", step(1)],
      ["workspace.previous_tab", step(-1)],
      [
        "workspace.recent_tab",
        once(() => {
          const { tabs, active } = state();
          const last = tabs
            .filter((tab) => tab.id !== active)
            .sort((a, b) => b.usedAt - a.usedAt)[0];
          if (last) showTab(last.id);
        }),
      ],
      ["workspace.move_tab_left", once(() => slide(-1))],
      ["workspace.move_tab_right", once(() => slide(1))],
      [
        "workspace.clear_tabs",
        once(() => {
          const { tabs, active } = state();
          for (const tab of tabs) if (tab.id !== active) closeTab(tab.id);
        }),
      ],
      ["navigation.back", onActive(goBack)],
      ["navigation.forward", onActive(goForward)],
      ["navigation.refresh", once(() => onActive(reloadPage)())],
      ["browser.hard_reload", once(() => onActive(hardReload)())],
      ["browser.focus_address", once(editAddress)],
      ["browser.find_in_page", once(() => latest.current.find())],
      ["browser.history", once(() => latest.current.history())],
      ["browser.devtools", once(() => onActive(toggleDevTools)())],
      ...Array.from({ length: 9 }, (_, index): [string, () => boolean] => [
        `workspace.tab_${index + 1}`,
        () => {
          const { tabs } = state();
          const tab = index === 8 ? tabs.at(-1) : tabs[index];
          if (tab) showTab(tab.id);
          return true;
        },
      ]),
    ];
    const stop = handlers.map(([id, run]) =>
      registerShortcutHandler(
        id,
        (invocation) => inside(invocation) && run(invocation),
        () => true,
        100,
      ),
    );
    const onF12 = (event: KeyboardEvent) => {
      if (
        event.key !== "F12" ||
        !inside({ event }) ||
        event.repeat ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        event.shiftKey
      ) {
        return;
      }
      const { active } = state();
      if (!active) return;
      event.preventDefault();
      toggleDevTools(active);
    };
    window.addEventListener("keydown", onF12, true);
    return () => {
      window.removeEventListener("keydown", onF12, true);
      stop.forEach((remove) => remove());
    };
  }, [root]);
}
