import { desktopOs } from "@/shared/platform/desktop_os";

/**
 * Whether what opens now was pressed with ⌘ (Ctrl elsewhere) held, which asks for a tab of its own.
 * It is only true while that press is being handled.
 */
export function pressAsksForNewTab(): boolean {
  const event = window.event;
  if (!(event instanceof MouseEvent) || event.type !== "click") return false;
  return desktopOs() === "macos" ? event.metaKey : event.ctrlKey;
}
