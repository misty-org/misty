// T3 Code shortcuts/chatRouteCommands.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Resolve the current project from the focused channel. The same dialog as
// New thread still requires an explicit Create before sending a request.
import { useRef } from "react";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, spaceWindow, useWorkspaceViewShown } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { useThreadStore } from "./thread_store";
import type { ThreadPlace } from "./thread_types";

export function useNewThreadShortcut(
  account: string,
  place: ThreadPlace | undefined,
  enabled: boolean,
  request: (current: () => boolean) => void,
) {
  const root = useRef<HTMLDivElement>(null);
  const shown = useWorkspaceViewShown();
  const current = (
    element: HTMLElement,
    thread: ThreadPlace,
    generation: number,
    profile: string,
  ) => {
    const { channelId, spaceId, agentId, threadId, projectId } = thread;
    const channel = useThreadStore.getState().channels[channelId];
    return (
      !!account &&
      !!profile &&
      !isAPISessionTransitioning() &&
      !isAPISignedOut() &&
      readAPIAccountId() === account &&
      generation === readAPISessionGeneration() &&
      currentProfile().id === profile &&
      spaceWindow().spaceId === spaceId &&
      root.current === element &&
      element.isConnected &&
      !!element.getClientRects().length &&
      !element.closest("[data-tab-kept],[hidden]") &&
      !!channel?.loaded &&
      !channel.error &&
      channel.place.channelId === channelId &&
      channel.place.spaceId === spaceId &&
      channel.place.agentId === agentId &&
      channel.place.projectId === projectId &&
      channel.referenceSession?.accountId === account &&
      channel.referenceSession.generation === generation &&
      channel.threads.some(
        (row) =>
          row.id === threadId && row.space_id === spaceId && row.conversation_id === channelId,
      )
    );
  };
  const ready = () => {
    const target = document.activeElement;
    return !!(
      shown &&
      enabled &&
      place &&
      root.current &&
      target &&
      root.current.contains(target) &&
      !target.closest(
        "[inert],[aria-hidden=true],[data-terminal-pane],[data-herdr-stage],.xterm,.cm-editor,[data-browser-shortcuts]",
      ) &&
      !document.querySelector(
        "[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed]),[data-misty-dictating]",
      )
    );
  };
  useShortcutHandler(
    "chat.new",
    ({ event }) => {
      const element = root.current;
      if (
        !element ||
        !place ||
        event.target !== document.activeElement ||
        event.repeat ||
        event.isComposing ||
        event.keyCode === 229
      )
        return false;
      const generation = readAPISessionGeneration();
      const profile = currentProfile().id;
      const valid = () => current(element, place, generation, profile);
      if (!valid()) return false;
      request(valid);
    },
    ready,
  );
  return root;
}
