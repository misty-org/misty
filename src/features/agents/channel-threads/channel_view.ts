import { commitScrollPosition } from "@misty/ui";
import { create } from "zustand";
import { sidePanelShown, useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { loadOlder, useThreadStore } from "./thread_store";
import type { ThreadPlace } from "./thread_types";

export type ChannelView = "threads" | "pinned" | "members";

interface ChannelViewState {
  channelId: string;
  view: ChannelView | null;
}

export const useChannelView = create<ChannelViewState>(() => ({
  channelId: "",
  view: null,
}));

export function useOpenChannelView(channelId: string): ChannelView | null {
  return useChannelView((state) => (state.channelId === channelId ? state.view : null));
}

export function showChannelView(channelId: string, view: ChannelView) {
  useSidePanel.getState().park();
  useChannelView.setState({ channelId, view });
}

export function closeChannelView() {
  useChannelView.setState({ view: null });
}

export function toggleChannelView(channelId: string, view: ChannelView) {
  const state = useChannelView.getState();
  if (state.channelId === channelId && state.view === view) closeChannelView();
  else showChannelView(channelId, view);
}

useSidePanel.subscribe((state, previous) => {
  const opened =
    (state.activity && !previous.activity) || (sidePanelShown(state) && !sidePanelShown(previous));
  if (opened && useChannelView.getState().view) closeChannelView();
});

const nextFrame = () =>
  new Promise<void>((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
  );

function messageElement(nonce: string) {
  return document.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(nonce)}"]`);
}

export async function jumpToThreadMessage(
  place: ThreadPlace,
  seq: number,
  nonce: string,
): Promise<boolean> {
  for (let attempt = 0; attempt < 40; attempt += 1) {
    const found = messageElement(nonce);
    if (found) {
      found.scrollIntoView({ block: "center" });
      commitScrollPosition(found);
      return true;
    }
    const entry = useThreadStore.getState().threads[place.threadId];
    if (!entry) return false;
    const oldest = entry.messages[0]?.row.seq ?? 0;
    if (entry.hasOlder && (!oldest || oldest > seq)) await loadOlder(place);
    else if (attempt > 3) return false;
    await nextFrame();
  }
  return false;
}
