import { notify } from "@misty/ui";
import type { Terminal } from "@xterm/xterm";

// Herdr emits OSC 52 for paired selections and as a fallback when the local
// clipboard provider fails. Treat both streams as untrusted. Never answer
// clipboard reads, write on receipt, or keep an offer after detach.
export function terminalClipboard(
  term: Terminal,
  available: () => boolean,
  source: "local" | "paired",
) {
  let offer: ReturnType<typeof notify> | undefined;
  const handler = term.parser.registerOscHandler(52, (payload) => {
    if (!available() || !payload.startsWith("c;") || payload.length > 87_386) return true;
    let text: string;
    try {
      const raw = atob(payload.slice(2));
      if (!raw || raw.length > 65536) return true;
      text = new TextDecoder("utf-8", { fatal: true }).decode(
        Uint8Array.from(raw, (char) => char.charCodeAt(0)),
      );
    } catch {
      return true;
    }
    if (!text || [...text].some((c) => /\p{Cc}/u.test(c) && !["\t", "\r", "\n"].includes(c)))
      return true;
    offer?.dismiss();
    const pending = notify({
      message:
        source === "paired"
          ? "Copy the selection from paired terminal?"
          : "Copy the selection from local terminal?",
      action: {
        label: "Copy",
        onSelect: async () => {
          if (offer !== pending || !available()) return;
          offer = undefined;
          try {
            await navigator.clipboard.writeText(text);
          } catch {
            notify({ tone: "error", message: "Couldn't copy the terminal selection." });
          }
        },
      },
      onDismiss: () => {
        if (offer === pending) offer = undefined;
      },
    });
    offer = pending;
    return true;
  });
  const dismiss = () => {
    offer?.dismiss();
    offer = undefined;
  };
  return {
    dismiss,
    dispose() {
      handler.dispose();
      dismiss();
    },
  };
}
