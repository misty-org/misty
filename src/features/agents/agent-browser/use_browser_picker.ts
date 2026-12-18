// Adapted from Orca browser-pane/annotate/use-browser-guest-annotate-tools.
// MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { notify, type BrowserElementPickerProps, type BrowserPickMode } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { visibleBrowserSurface } from "@/shared/shortcuts/browser_commands";

type Session = { id: string; scopeId: string; token: string };
type Pick = { session: Session; mode: BrowserPickMode; selector?: string };

export interface PickedElementPayload {
  selector: string;
  url: string;
  mode: BrowserPickMode;
  note?: string;
}

export function formatPickedElementPrompt(payload: PickedElementPayload): string {
  const lines = [`Page: ${payload.url}`, `Selector: ${payload.selector}`];
  if (payload.note?.trim()) lines.unshift(payload.note.trim());
  return lines.join("\n");
}

type Options = {
  owner: string;
  page: string;
  scopeId: string;
  url: string;
  enabled: boolean;
  section: RefObject<HTMLElement | null>;
  onSendToChat?: (payload: PickedElementPayload) => void | Promise<void>;
};
const pick = (session: Session, operation: "start" | "verify" | "cancel") =>
  invoke<string | null>("browser_webview_pick_element", { request: { ...session, operation } });
const cancel = (session: Session) => void pick(session, "cancel").catch(() => undefined);
const valid = (path: string | null): path is string =>
  typeof path === "string" && /^body( > :nth-child\([1-9]\d{0,3}\)){1,32}$/.test(path);

// WebKit requires the write to begin during the user's Copy gesture. The
// promised text only resolves after the same live element is reverified.
async function copyAfterVerification(verified: Promise<string>) {
  if (typeof ClipboardItem === "function" && navigator.clipboard?.write) {
    const text = verified.then((value) => new Blob([value], { type: "text/plain" }));
    await navigator.clipboard.write([new ClipboardItem({ "text/plain": text })]);
  } else {
    const text = await verified;
    await navigator.clipboard.writeText(text);
  }
}

export function useBrowserPicker({
  owner,
  page,
  scopeId,
  url,
  enabled,
  section,
  onSendToChat,
}: Options) {
  const [selection, setSelection] = useState<Pick>();
  const active = useRef<Session | undefined>(undefined);
  const available = enabled && !!page && !!scopeId && /^https?:\/\//i.test(url);
  const eligible = () => {
    const tab = agentTab(scopeId);
    return (
      available &&
      tab?.byPerson &&
      !tab.busy &&
      tab.viewId === page &&
      visibleBrowserSurface(section.current) &&
      section.current.dataset.browserShortcuts === page
    );
  };
  const current = (session: Session) => active.current === session && eligible();
  const close = () => {
    const session = active.current;
    active.current = undefined;
    setSelection(undefined);
    if (session) cancel(session);
  };
  useLayoutEffect(() => {
    setSelection(undefined);
    return () => {
      const session = active.current;
      active.current = undefined;
      if (session) cancel(session);
    };
  }, [owner, page, scopeId, url, available]);

  function start(mode: BrowserPickMode) {
    if (!eligible()) return;
    if (active.current) {
      close();
      return;
    }
    const session = { id: page, scopeId, token: crypto.randomUUID() };
    active.current = session;
    setSelection({ session, mode });
    void pick(session, "start").then(
      (selector) => {
        if (!current(session)) return;
        if (valid(selector)) setSelection({ session, mode, selector });
        else close();
      },
      () => {
        if (!current(session)) return;
        close();
        notify({ message: "Can’t select an element on this page.", tone: "error" });
      },
    );
  }

  const sendToChat =
    available && onSendToChat && selection?.selector && active.current === selection.session
      ? async (note?: string) => {
          const { session, selector, mode } = selection;
          if (!selector || !current(session)) return;
          try {
            const path = await pick(session, "verify");
            if (!current(session) || !valid(path) || path !== selector) {
              notify({ message: "This element changed. Select it again.", tone: "error" });
              return;
            }
            await onSendToChat({
              selector,
              url,
              mode,
              ...(note?.trim() ? { note: note.trim() } : {}),
            });
            if (!current(session)) return;
            close();
            notify({ message: "Sent selected element to chat." });
          } catch {
            if (current(session)) {
              notify({ message: "Couldn’t send the selected element to chat.", tone: "error" });
            }
          }
        }
      : undefined;

  const panel: BrowserElementPickerProps | undefined =
    available && selection && active.current === selection.session
      ? {
          mode: selection.mode,
          selector: selection.selector,
          onCancel: close,
          ...(sendToChat ? { onSendToChat: (note) => sendToChat(note) } : {}),
          onCopy: async (note) => {
            const { session, selector } = selection;
            if (!selector || !current(session)) return;
            let stale = false;
            const verified = pick(session, "verify").then((path) => {
              if (!current(session) || !valid(path) || path !== selector) {
                stale = true;
                throw new Error("Selection changed");
              }
              return note ? [note, selector].join("\n") : selector;
            });
            try {
              await copyAfterVerification(verified);
              if (!current(session)) return;
              close();
              notify({ message: note ? "Copied note and selector." : "Copied selector." });
            } catch {
              if (current(session))
                notify({
                  message: stale
                    ? "This element changed. Select it again."
                    : "Couldn’t copy the selection.",
                  tone: "error",
                });
            }
          },
        }
      : undefined;

  return {
    start: available ? start : undefined,
    token: selection?.session.token,
    panel,
    sendToChat,
  };
}
