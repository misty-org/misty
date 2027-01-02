import type { UnlistenFn } from "@tauri-apps/api/event";
import { listen } from "@tauri-apps/api/event";
import { pageTookKeyboard } from "@app/windows";

/** Puts the window's own focus aside when a page takes the keyboard. */
export function listenBrowserInteractionEvents({
  isDisposed,
}: {
  isDisposed: () => boolean;
}): Promise<UnlistenFn>[] {
  return [
    listen<{ id: string }>("misty://browser-focus", ({ payload }) => {
      if (!isDisposed()) pageTookKeyboard(payload.id);
    }),
  ];
}
