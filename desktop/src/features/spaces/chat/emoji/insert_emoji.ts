/** Keep the selected range while the picker owns focus. */
export function insertEmoji(
  area: HTMLTextAreaElement | null,
  text: string,
  emoji: string,
  update: (next: string) => void,
) {
  const current = area?.value === text ? area : null;
  const start = current?.selectionStart ?? text.length;
  const end = current?.selectionEnd ?? start;
  const next = text.slice(0, start) + emoji + text.slice(end);
  const caret = start + emoji.length;
  update(next);
  requestAnimationFrame(() => {
    if (!current?.isConnected || current.value !== next) return;
    current.setSelectionRange(caret, caret);
    if (!document.activeElement?.closest('[data-slot="popover-content"]')) current.focus();
  });
}
