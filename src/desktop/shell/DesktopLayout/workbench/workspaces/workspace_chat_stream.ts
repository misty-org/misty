/* eslint-disable no-control-regex -- intentionally stripping terminal escape/control sequences */
// Strips ANSI/CSI/OSC/APC terminal escape sequences into readable streaming text
// for the workspace chat view when no saved structured transcript exists yet.
const OSC_RE = /\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g;
const DCS_APC_RE = /\x1b[_PX^][\s\S]*?(?:\x07|\x1b\\)/g;
const CSI_RE = /\x1b\[[0-?]*[ -/]*[@-~]/g;
const ESC_SINGLE_RE = /\x1b[@-Z\\-_]/g;
const CTRL_RE = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/g;

export interface StreamMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
}

export function stripTerminalEscapes(raw: string): string {
  const cleaned = raw
    .replace(OSC_RE, "")
    .replace(DCS_APC_RE, "")
    .replace(CSI_RE, "")
    .replace(ESC_SINGLE_RE, "")
    .replace(CTRL_RE, "");

  // Apply carriage returns per line so spinner redraws overwrite instead of concatenating.
  const lines = cleaned.replace(/\r\n/g, "\n").split("\n");
  const resolved = lines
    .map((line) => {
      if (!line.includes("\r")) return line;
      const parts = line.split("\r").filter((part) => part.length > 0);
      return parts.length ? parts[parts.length - 1]! : "";
    })
    .map((line) => line.trimEnd());

  return resolved
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}
