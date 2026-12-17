// T3 Code chatRouteCommands.ts, 3230a8a3 (MIT © 2026 T3 Tools Inc.).
// A fresh local tab has no project binding, no agent and no implicit handoff.
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { agentDraftsPath } from "@/shared/lib/agent_draft_route";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";

export function useProjectlessDraftShortcut(account: string, space: string) {
  const profile = currentProfile().id;
  const generation = readAPISessionGeneration();
  const windowId = currentWindowId();
  const ready = () =>
    !!(
      account &&
      space &&
      profile &&
      hasTauriInternals() &&
      !isMobileApp() &&
      readAPIAccountId() === account &&
      generation === readAPISessionGeneration() &&
      !isAPISignedOut() &&
      !isAPISessionTransitioning() &&
      currentProfile().id === profile &&
      currentWindowId() === windowId &&
      spaceWindow().spaceId === space &&
      !document.activeElement?.closest(
        ".xterm,.cm-editor,[data-terminal-pane],[data-herdr-stage],[data-private-editor],[data-browser-shortcuts],[data-tab-kept],[hidden],[inert]",
      ) &&
      !document.querySelector(
        "[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed]),[data-misty-dictating]",
      )
    );
  useShortcutHandler(
    "chat.newWithoutProject",
    ({ event }) => {
      if (
        event.repeat ||
        event.keyCode === 229 ||
        event.isComposing ||
        (event.target && event.target !== document.activeElement)
      )
        return false;
      requestOpenRoute(agentDraftsPath, true);
      return true;
    },
    ready,
  );
}
