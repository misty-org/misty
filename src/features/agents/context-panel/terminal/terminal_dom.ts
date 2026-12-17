export const hiddenPanel = '[inert], [hidden], [aria-hidden="true"]';

export function canFocusPane(host: HTMLElement) {
  if (!host.isConnected || host.closest(hiddenPanel)) return false;
  const active = host.ownerDocument.activeElement;
  if (!active || host.contains(active) || active.closest(hiddenPanel)) return true;
  // The host may finish reconnecting after the user moved into search,
  // a message composer or a dialog. Preserve that focus. Switching splits
  // inside the same terminal panel still needs to move xterm's textarea.
  const overlay = active.closest('[role="dialog"], [role="alertdialog"], [role="menu"]');
  if (overlay && !overlay.contains(host)) return false;
  if (active.closest(".xterm") && host.closest(".terminal-panel")?.contains(active)) return true;
  return !active.closest(
    'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"]',
  );
}

export function waitForFontLoad(family: string, size: number): Promise<void> {
  const fonts = typeof document !== "undefined" ? document.fonts : undefined;
  if (!fonts || typeof fonts.load !== "function") return Promise.resolve();
  try {
    return fonts.load(`${size}px ${family}`).then(
      () => undefined,
      () => undefined,
    );
  } catch {
    return Promise.resolve();
  }
}

export async function waitForLayout(family: string, size: number) {
  await Promise.race([
    waitForFontLoad(family, size),
    new Promise((resolve) => window.setTimeout(resolve, 300)),
  ]);
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
}

// Overlay and mode switches can hide a pane without changing its geometry.
// Observe only this terminal's ancestors, never the high-volume xterm DOM.
export function observeTerminalVisibility(host: HTMLElement, refresh: () => void) {
  const observer = new MutationObserver(refresh);
  const attributeFilter = ["hidden", "inert", "aria-hidden"];
  for (let node: HTMLElement | null = host; node; node = node.parentElement) {
    observer.observe(node, { attributes: true, attributeFilter });
  }
  return { dispose: () => observer.disconnect() };
}
