import { notify } from "@misty/ui";
import type { Terminal } from "@xterm/xterm";
import { terminalClipboard } from "./terminal_clipboard";

export function terminalFeedback(
  term: Terminal,
  available: () => boolean,
  source: "local" | "paired",
) {
  let disposed = false;
  const active = () => !disposed && available();
  const clipboard = terminalClipboard(term, active, source);
  let alert: ReturnType<typeof notify> | undefined;
  let lastShown = -Infinity;
  // OSC is arbitrary process output, even when tagged. Only render inert, attributed
  // text in the owning view. Never bridge it to OS notifications or app actions.
  const handler = term.parser.registerOscHandler(9, (payload) => {
    if (!payload.startsWith("Misty;")) return false;
    if (!active() || payload.length > 1024) return true;
    const now = performance.now();
    if (now - lastShown < 1500) return true;
    const clean = payload
      .slice(6)
      .replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]+/gu, " ")
      .trim();
    if (!clean) return true;
    lastShown = now;
    const label = source === "paired" ? "Paired terminal" : "Local terminal";
    const text = Array.from(clean).slice(0, 220).join("");
    alert?.dismiss();
    const current = notify({
      message: label + " — " + text,
      onDismiss: () => {
        if (alert === current) alert = undefined;
      },
    });
    alert = current;
    return true;
  });
  const dismiss = () => {
    clipboard.dismiss();
    alert?.dismiss();
    alert = undefined;
  };
  return {
    dismiss,
    dispose() {
      disposed = true;
      handler.dispose();
      clipboard.dispose();
      dismiss();
    },
  };
}
