import { useEffect, useRef } from "react";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { commandRegistry } from "@/features/commands";
import { claimShortcuts } from "@/features/shortcuts";
import { filesCommands } from "@/shared/shortcuts/files_commands";
import { keyCommands } from "./views/browser_parts";
import { useFilesChoices } from "./settings/files_choices";
import { filesCommandFor, filesRun, keepsItsKeys } from "./files_keys";
import { useShownInFiles } from "./show_in_files";
import { activeTab, type TabsStore } from "./store/tabs_store";

type Claim = (event: KeyboardEvent) => boolean;

const claims = new Set<Claim>();
let release: (() => void) | null = null;

/** Files can be open in more than one of the window's panes, and an element has one claim. */
function claim(own: Claim) {
  claims.add(own);
  release ??= claimShortcuts(document.documentElement, (event) =>
    [...claims].some((each) => each(event)),
  );
  return () => {
    claims.delete(own);
    if (claims.size) return;
    release?.();
    release = null;
  };
}

let pages = 0;

/**
 * Files' part in the rest of Misty: its commands are in Misty's search while Files is the page in
 * use, their shortcuts go ahead of the window's while the keyboard is on the items, and a file
 * found in Misty's search is shown here.
 */
export function useFilesCommands(tabs: TabsStore) {
  const focused = useWorkspaceViewFocused();
  const choices = useFilesChoices();
  const latest = useRef({ focused, choices });
  latest.current = { focused, choices };
  useShownInFiles(tabs, focused);
  useEffect(() => {
    const page = (pages += 1);
    const pane = () => activeTab(tabs.getState()).pane;
    const run = (id: string) => {
      if (!latest.current.focused) return undefined;
      const { setInfo, setView, toggleHidden } = latest.current.choices;
      const at = pane();
      const focusSearch = () => at.searchRef.current?.focus();
      return filesRun(id, keyCommands(at, { setInfo, setView, toggleHidden, focusSearch, tabs }));
    };
    const stops = filesCommands
      // Which tag is which shows only in its menu.
      .filter(({ id }) => !id.startsWith("files.tag_"))
      .map(({ id, label, aliases }) =>
        commandRegistry.register({
          id: `${id}:${page}`,
          title: () => label,
          keywords: () => ["files", ...aliases],
          shortcutId: id,
          available: () => Boolean(run(id)),
          // The search closes first, which gives the keyboard back to the items.
          run: () => requestAnimationFrame(() => run(id)?.()),
        }),
      );
    stops.push(
      claim((event) => {
        const { target } = event;
        if (!(target instanceof Element) || !pane().area.current?.contains(target)) return false;
        const id = keepsItsKeys(target) ? undefined : filesCommandFor(event);
        return id !== undefined && run(id) !== undefined;
      }),
    );
    return () => stops.forEach((stop) => stop());
  }, [tabs]);
}
