import { command } from "./factory";

// These are private to an active browser surface. Keep them out of global
// shortcut settings, the launcher, workspace pages and the native app menu.
export const browserCommands = [
  // Browser-scoped defaults adapted from Orca's definitions-core-2/3 (MIT).
  command("browser.focus_address", "Focus browser address", {
    description: "Select the full address of the active browser tab.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+L",
    windows: "Ctrl+L",
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("browser.find_in_page", "Find in page", {
    description: "Search the visible page in this browser tab.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+F",
    windows: "Ctrl+F",
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("browser.hard_reload", "Hard reload browser tab", {
    description: "Reload the visible page from its origin.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+Shift+R",
    windows: null,
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("browser.grab_element", "Grab page element", {
    description: "Select an element in a person-owned tab to copy its selector.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+C",
    windows: null,
    allowShadowing: true,
  }),
  command("browser.annotate_element", "Annotate page element", {
    description: "Write a private note about a selected element.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+Shift+C",
    windows: null,
    allowShadowing: true,
  }),
  command("browser.history", "Show browser history", {
    description: "Find pages visited in this browser view.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+Y",
    windows: "Ctrl+H",
    allowInEditable: true,
  }),
  command("browser.devtools", "Toggle developer tools", {
    description: "Open or close Chrome Developer Tools for the active browser tab.",
    category: "Browser",
    scope: "tool:browser",
    mac: "Cmd+Alt+I",
    windows: "Ctrl+Shift+I",
    allowInEditable: true,
    allowShadowing: true,
  }),
];

export function visibleBrowserSurface(host: HTMLElement | null): host is HTMLElement {
  return Boolean(
    host?.isConnected &&
    !host.closest("[hidden],[inert],[aria-hidden=true],[data-tab-kept]") &&
    (typeof host.checkVisibility !== "function" ||
      host.checkVisibility({ visibilityProperty: true })),
  );
}
