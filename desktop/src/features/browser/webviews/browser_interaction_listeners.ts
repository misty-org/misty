import type { UnlistenFn } from "@tauri-apps/api/event";
import { listen } from "@tauri-apps/api/event";

/** Lets go of the window's own focus when a page takes it. */
export function listenBrowserInteractionEvents({
  isDisposed,
}: {
  isDisposed: () => boolean;
}): Promise<UnlistenFn>[] {
  return [
    listen<{ id: string }>("misty://browser-focus", () => {
      if (isDisposed()) return;
      const active = document.activeElement;
      if (active instanceof HTMLElement && active !== document.body) active.blur();
    }),
  ];
}
