export type AppQuitMode = "background" | "linked" | "ask" | "stop_if_idle" | "none";

const QUIT_MODE_KEY = "misty.app.quitMode.v1";

export const QUIT_MODE_OPTIONS: ReadonlyArray<{
  value: AppQuitMode;
  label: string;
  description: string;
}> = [
  {
    value: "ask",
    label: "Ask every time",
    description: "Ask whether to keep agents in the background or stop everything.",
  },
  {
    value: "background",
    label: "Keep running in background",
    description: "Hide Misty to the menu bar or system tray so agents keep working.",
  },
  {
    value: "linked",
    label: "Stop agents and quit",
    description: "Stop running agents and quit Misty immediately when no files are unsaved.",
  },
  {
    value: "stop_if_idle",
    label: "Quit if idle, else background",
    description:
      "Quit when nothing is running; stay in the background if agents or terminals are active.",
  },
  {
    value: "none",
    label: "Prevent accidental quit",
    description: "Ignore window-close quit requests and keep Misty open.",
  },
];

export function readQuitMode(): AppQuitMode {
  try {
    const raw = window.localStorage.getItem(QUIT_MODE_KEY);
    if (
      raw === "background" ||
      raw === "linked" ||
      raw === "ask" ||
      raw === "stop_if_idle" ||
      raw === "none"
    ) {
      return raw;
    }
  } catch {}
  return "ask";
}

export function writeQuitMode(mode: AppQuitMode) {
  try {
    window.localStorage.setItem(QUIT_MODE_KEY, mode);
    window.dispatchEvent(new CustomEvent("misty:quit-mode-changed", { detail: mode }));
  } catch {}
}
