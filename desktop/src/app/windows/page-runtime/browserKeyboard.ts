import { invoke } from "@tauri-apps/api/core";
import { visibleBrowserSurface } from "@shared/shortcuts/browserCommands";
import { visibleRuntimeIds } from "./browserRuntimeSets";

// A web page is a window of its own with its own focus, so the keyboard moves between it and Misty.
// This makes the two act as one document: each side finds its place again when the keyboard is back.

const textField = 'input, textarea, [contenteditable]:not([contenteditable="false"])';
const composer =
  "textarea[data-slot=message-composer-text], [data-slot=message-composer-text] textarea";
const area = "[data-workspace-side-panel], [data-workspace-pane]";

/** The field a page took the keyboard from, and where its caret was. */
let resting: { field: HTMLElement; range?: Range } | null = null;
/** The page that had the keyboard last, until the person is back in Misty. */
let keyboardPage = "";
/** Misty's window has the keyboard again, and the cursor hasn't said yet where. */
let returning = false;

const focusIsFree = () => !document.activeElement || document.activeElement === document.body;
const usable = (field: HTMLElement) => visibleBrowserSurface(field) && !field.matches(":disabled");

/** Lets go of Misty's own focus, so shortcuts pressed in the page don't act on a field here. */
export function pageTookKeyboard(id: string): void {
  keyboardPage = id;
  returning = false;
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || active === document.body) return;
  resting = null;
  if (active.matches(textField)) {
    const selection = window.getSelection();
    // Inputs keep their own caret. An editor's is part of the document.
    const range = selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : undefined;
    const inside = range && active.isContentEditable && active.contains(range.startContainer);
    resting = { field: active, range: inside ? range : undefined };
  }
  active.blur();
}

/** Hands the keyboard back to the page that had it, unless something in Misty has taken it. */
export function returnKeyboardToPage(): void {
  if (!keyboardPage) return;
  window.requestAnimationFrame(() => {
    if (!keyboardPage || !document.hasFocus() || !focusIsFree()) return;
    // The person's tabs share one place, so the open one carries on for the one before it.
    const id = visibleRuntimeIds.has(keyboardPage)
      ? keyboardPage
      : [...visibleRuntimeIds].find((shown) => shown.startsWith("page-"));
    if (!id) return;
    void invoke("browser_tab_control", { tabId: id, control: { action: "focus" } }).catch(
      () => undefined,
    );
  });
}

/** The message box of the chat under the cursor, or else the field that was being typed in. */
function resumeTyping(under: Element): void {
  const last = resting;
  resting = null;
  const place = under.closest(area);
  const message = [...(place?.querySelectorAll<HTMLElement>(composer) ?? [])].find(usable);
  if (last && usable(last.field) && (!message || place?.contains(last.field))) {
    last.field.focus({ preventScroll: true });
    if (!last.range?.startContainer.isConnected) return;
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(last.range);
    return;
  }
  message?.focus({ preventScroll: true });
}

/** Follows the cursor back from a page: what it lands on gets the keyboard, without a click. */
export function watchBrowserKeyboard(): () => void {
  const listening = new AbortController();
  const { signal } = listening;
  window.addEventListener("focus", () => (returning = Boolean(keyboardPage)), { signal });
  window.addEventListener(
    "pointermove",
    ({ target, buttons }) => {
      if (!returning || buttons || !(target instanceof Element)) return;
      // Over a page that a menu or dialog covers, which gets the keyboard back itself.
      if (target.closest("[data-browser-page-host]")) return;
      returning = false;
      if (!focusIsFree()) return;
      keyboardPage = "";
      resumeTyping(target);
    },
    { capture: true, passive: true, signal },
  );
  window.addEventListener(
    "pointerdown",
    () => {
      // A click chooses its own place.
      returning = false;
      keyboardPage = "";
    },
    { capture: true, passive: true, signal },
  );
  return () => listening.abort();
}
