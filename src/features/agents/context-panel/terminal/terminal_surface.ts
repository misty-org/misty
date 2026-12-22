import type { TerminalWorkspace } from "@misty/ui";
import { create } from "zustand";
import type { TerminalPane } from "./terminal_store";

// Renderer hints only. Never persist folder paths or take a remembered id as
// evidence of ownership. The host lists live clients for this window and Space.
interface Selection {
  view?: TerminalWorkspace;
  client?: string;
  detached?: boolean;
  // Preserve an explicit detach when moving the panel between modes. A
  // later selection of a shell or new launch reveals it again.
  shellsDetached?: boolean;
  // Project paths stay in memory only. The empty marker identifies Misty's
  // private scratch folder, which the host derives again for this owner.
  folder?: string;
}

export const herdrClientId =
  /^tui-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const storageKey = "misty.terminalSurfaces.v1";

function savedSurfaces(): Record<string, Selection> {
  const saved: Record<string, Selection> = {};
  try {
    const raw = JSON.parse(sessionStorage.getItem(storageKey) ?? "{}") as Record<
      string,
      Selection & { scratch?: boolean }
    >;
    for (const [scope, entry] of Object.entries(raw)) {
      if (!entry || !scope.startsWith("[")) continue;
      const view = entry.view === "shells" ? "shells" : "herdr";
      if (typeof entry.client === "string" && herdrClientId.test(entry.client)) {
        saved[scope] = { view, client: entry.client, detached: entry.detached === true };
        if (entry.scratch === true) saved[scope].folder = "";
      } else {
        saved[scope] = { view };
      }
      if (view === "shells" && entry.shellsDetached === true) saved[scope].shellsDetached = true;
    }
  } catch {
    // Private browsing and a corrupt preference must not block a fresh inventory.
  }
  return saved;
}

export const useTerminalSurface = create<Record<string, Selection>>(savedSurfaces);

// sessionStorage is local to this webview. The scope includes the account,
// profile, window and Space. Paired computer connections are never restored.
useTerminalSurface.subscribe((state) => {
  try {
    const preferences = Object.entries(state).map(
      ([key, { view, client, detached, shellsDetached, folder }]) => [
        key,
        {
          view,
          client,
          detached,
          shellsDetached: shellsDetached || undefined,
          scratch: folder === "" || undefined,
        },
      ],
    );
    sessionStorage.setItem(storageKey, JSON.stringify(Object.fromEntries(preferences)));
  } catch {
    // An unavailable preference store leaves cross-mode selection in memory.
  }
});

export function selectTerminalSurface(
  scope: string,
  view: TerminalWorkspace,
  shellsDetached = false,
) {
  useTerminalSurface.setState((state) => ({ [scope]: { ...state[scope], view, shellsDetached } }));
}

export function selectHerdrClient(
  scope: string,
  pane: string | TerminalPane,
  detached = false,
  preserveView = false,
) {
  const { id, folder } = typeof pane === "string" ? { id: pane, folder: undefined } : pane;
  useTerminalSurface.setState((state) => ({
    [scope]: {
      view: preserveView ? state[scope]?.view : "herdr",
      client: id,
      folder,
      detached,
    },
  }));
}
