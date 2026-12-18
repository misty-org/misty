import { useEffect, type Dispatch, type RefObject, type SetStateAction } from "react";
import { formatPickedElementPrompt, type PickedElementPayload } from "./use_browser_picker";

export const BROWSER_ELEMENT_TO_CHAT_EVENT = "misty:browser-element-to-chat";

export interface BrowserElementToChatDetail {
  conversationId?: string;
  prompt: string;
}

export function dispatchBrowserElementToChat(detail: BrowserElementToChatDetail): void {
  window.dispatchEvent(
    new CustomEvent<BrowserElementToChatDetail>(BROWSER_ELEMENT_TO_CHAT_EVENT, { detail }),
  );
}

export function sendPickedElementToChat(
  conversationId: string | undefined,
  payload: PickedElementPayload,
): void {
  dispatchBrowserElementToChat({
    conversationId,
    prompt: formatPickedElementPrompt(payload),
  });
}

export function useBrowserElementToChatListener(
  conversationId: string | undefined,
  setDraft: Dispatch<SetStateAction<string>>,
  textareaRef?: RefObject<HTMLTextAreaElement | null>,
): void {
  useEffect(() => {
    const onPrompt = (event: Event) => {
      const detail = (event as CustomEvent<BrowserElementToChatDetail>).detail;
      if (!detail?.prompt) return;
      if (detail.conversationId && conversationId && detail.conversationId !== conversationId)
        return;
      setDraft((prev) => [prev.trimEnd(), detail.prompt].filter(Boolean).join("\n\n"));
      textareaRef?.current?.focus();
    };
    window.addEventListener(BROWSER_ELEMENT_TO_CHAT_EVENT, onPrompt);
    return () => window.removeEventListener(BROWSER_ELEMENT_TO_CHAT_EVENT, onPrompt);
  }, [conversationId, setDraft, textareaRef]);
}
