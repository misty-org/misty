import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useBrowserTabs, type WebTab } from "./browserTabs";
import { sendToActiveComposer } from "./sendToChat";
import { livePage, pageScope } from "./webPages";

export interface PickedElementPayload {
  tagName: string;
  selector: string;
  outerHtml: string;
  textPreview: string;
  url: string;
  boundingBox: [number, number, number, number];
  computedStyles: [string, string][];
}

interface PickerPickResponse {
  cancelled: boolean;
  element?: PickedElementPayload;
  formatted?: string;
}

export interface AnnotatingSnapshot {
  tabId: string;
  viewId: string;
  url: string;
  title: string;
  dataUrl: string;
}

interface PageAnnotateState {
  picking: { tabId: string; viewId: string } | null;
  capturing: boolean;
  annotating: AnnotatingSnapshot | null;
}

export const usePageAnnotate = create<PageAnnotateState>(() => ({
  picking: null,
  capturing: false,
  annotating: null,
}));

function errorMessage(error: unknown, fallback: string): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message.trim()) return error.message;
  return fallback;
}

let pickGeneration = 0;

export function stopElementPick() {
  const current = usePageAnnotate.getState().picking;
  pickGeneration += 1;
  if (!current) return;
  usePageAnnotate.setState({ picking: null });
  if (hasTauriInternals()) {
    void invoke("browser_picker_cancel", {
      request: { id: current.viewId, scopeId: pageScope(current.viewId) },
    }).catch(() => undefined);
  }
}

export async function startElementPick(tab?: WebTab, anchor?: HTMLElement | null) {
  if (!tab) return;
  if (tab.private) {
    notify({ message: "Private tabs can't be shared with agents.", tone: "error" });
    return;
  }
  const current = usePageAnnotate.getState().picking;
  if (current?.tabId === tab.id) {
    stopElementPick();
    return;
  }
  if (current) stopElementPick();

  const view = livePage(tab.id)?.view;
  if (!view || !hasTauriInternals()) {
    notify({ message: "Open a web page first to pick an element.", tone: "error" });
    return;
  }

  const generation = ++pickGeneration;
  usePageAnnotate.setState({ picking: { tabId: tab.id, viewId: view }, annotating: null });
  try {
    const result = await invoke<PickerPickResponse>("browser_picker_pick", {
      request: { id: view, scopeId: pageScope(view) },
    });
    if (pickGeneration !== generation) return;
    usePageAnnotate.setState({ picking: null });
    if (result.cancelled || !result.formatted) return;

    const outcome = await sendToActiveComposer({
      text: result.formatted,
      anchor: anchor ?? document.querySelector<HTMLElement>("[data-browser-shortcuts]"),
    });
    if (outcome === "sent") {
      notify({ message: "Added selected element to chat." });
    } else if (outcome === "clipboard") {
      notify({ message: "Copied selected element. Open a chat to paste it." });
    } else {
      notify({ message: "Open a chat composer to send the selected element.", tone: "error" });
    }
  } catch (error) {
    if (pickGeneration !== generation) return;
    usePageAnnotate.setState({ picking: null });
    notify({
      message: errorMessage(error, "Couldn't pick an element on this page."),
      tone: "error",
    });
  }
}

export async function startPageAnnotation(tab?: WebTab) {
  if (!tab) return;
  if (tab.private) {
    notify({ message: "Private tabs can't be captured for chat.", tone: "error" });
    return;
  }
  const view = livePage(tab.id)?.view;
  if (!view || !hasTauriInternals()) {
    notify({ message: "Open a web page first to annotate it.", tone: "error" });
    return;
  }
  if (usePageAnnotate.getState().picking) stopElementPick();
  if (usePageAnnotate.getState().capturing) return;

  usePageAnnotate.setState({ capturing: true });
  try {
    const result = await invoke<{ dataUrl?: string }>("browser_webview_picture", {
      request: { id: view, width: 1280 },
    });
    if (!result?.dataUrl) {
      throw new Error("The page gave no snapshot.");
    }
    usePageAnnotate.setState({
      capturing: false,
      annotating: {
        tabId: tab.id,
        viewId: view,
        url: tab.url,
        title: tab.title,
        dataUrl: result.dataUrl,
      },
    });
  } catch (error) {
    usePageAnnotate.setState({ capturing: false });
    notify({
      message: errorMessage(error, "Couldn't capture this page for annotation."),
      tone: "error",
    });
  }
}

export function closePageAnnotation() {
  usePageAnnotate.setState({ annotating: null });
}

useBrowserTabs.subscribe((state) => {
  const picking = usePageAnnotate.getState().picking;
  if (
    picking &&
    (state.active !== picking.tabId || !state.tabs.some((tab) => tab.id === picking.tabId))
  ) {
    stopElementPick();
  }
  const annotating = usePageAnnotate.getState().annotating;
  if (annotating && !state.tabs.some((tab) => tab.id === annotating.tabId)) {
    closePageAnnotation();
  }
});
