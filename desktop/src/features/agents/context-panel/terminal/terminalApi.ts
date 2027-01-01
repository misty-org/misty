import { invoke } from "@api/native/invoke";
import { agentAccountId } from "@features/agents/personal/agentAccount";

export const TERMINAL_OUTPUT_EVENT = "misty://terminal-output";
export const TERMINAL_CLOSED_EVENT = "misty://terminal-closed";
export const TERMINAL_STATE_EVENT = "misty://terminal-state";
export const TERMINAL_GONE = "That terminal has closed.";

export interface TerminalOutputChunk {
  id: string;
  data: string;
  reset?: boolean;
}

export interface TerminalState {
  id: string;
  agent: string | null;
  state: "idle" | "working" | "blocked" | "unknown";
  title: string | null;
  customLabel?: string | null;
}

export interface KeptTerminal {
  id: string;
  folder: string;
  title: string | null;
  running: boolean;
  shown: boolean;
}

/** What a terminal does at this moment. */
export interface TerminalNow {
  /** Something runs in front of its shell. */
  busy: boolean;
  program: string | null;
  agent: string | null;
  /** What is typed doesn't show, as at a password prompt. Null where the system doesn't say. */
  hidesInput: boolean | null;
}

interface TerminalHostInfo {
  platform: string;
  shellPath: string;
}

export const terminalAPI = {
  open: (
    id: string,
    folder: string,
    cols: number,
    rows: number,
    replay = false,
    attachOnly = false,
    modeScope?: string,
    pixelWidth?: number,
    pixelHeight?: number,
  ) =>
    invoke<void>("project_terminal_open", {
      account: agentAccountId(),
      id,
      folder,
      cols,
      rows,
      pixelWidth,
      pixelHeight,
      replay,
      attachOnly,
      modeScope,
    }),
  write: (id: string, data: string) => invoke<void>("project_terminal_write", { id, data }),
  resize: (id: string, cols: number, rows: number, pixelWidth?: number, pixelHeight?: number) =>
    invoke<void>("project_terminal_resize", { id, cols, rows, pixelWidth, pixelHeight }),
  close: (id: string) => invoke<void>("project_terminal_close", { id }),
  scrollback: (modeScope: string, id: string) =>
    invoke<string>("project_terminal_scrollback", { modeScope, id }),
  now: (modeScope: string, id: string) =>
    invoke<TerminalNow>("project_terminal_now", { modeScope, id }),
  label: (modeScope: string, id: string, name: string) =>
    invoke<void>("project_terminal_label", { modeScope, id, name }),
  list: () => invoke<KeptTerminal[]>("project_terminal_list"),
  modeTabs: (modeScope: string) => invoke<KeptTerminal[]>("project_terminal_list", { modeScope }),
  hostInfo: () => invoke<TerminalHostInfo>("project_terminal_host_info"),
};
