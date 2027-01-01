import { openRouteInNewWindow, spacesSnapshot } from "@app/windows";
import { invoke } from "@tauri-apps/api/core";
import { text } from "./askedChat";
import { routeOf } from "./tabTools";
import type { WindowTools } from "./windowTools";

interface OpenWindow {
  windowId: string;
  space: string | null;
  focused: boolean;
  minimized: boolean;
  /** The one that carries out this call. */
  this: boolean;
}

/** The open windows of this account. */
export async function openWindows() {
  const open = await invoke<OpenWindow[]>("agent_windows_list");
  const { spaces } = spacesSnapshot();
  return open.map(({ windowId, space, focused, minimized, this: own }) => ({
    windowId,
    space: spaces.find(({ id }) => id === space)?.name ?? null,
    inFront: focused,
    minimized,
    thisWindow: own,
  }));
}

export const windowsTools = {
  "windows.list": async () => ({ windows: await openWindows() }),

  "windows.open": async (input, here) => {
    if (input.show !== true)
      throw new Error("A new window comes in front of the owner. Ask with show true for that.");
    const route = routeOf(input, here);
    await openRouteInNewWindow(route);
    return { openedInNewWindow: route };
  },

  "windows.focus": async ({ windowId }) => {
    await invoke("agent_window_focus", { windowId: text(windowId) });
    return { inFront: text(windowId) };
  },
} satisfies WindowTools;
