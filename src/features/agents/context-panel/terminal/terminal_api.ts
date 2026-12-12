import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";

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
}

export interface KeptTerminal {
  id: string;
  folder: string;
  title: string | null;
  running: boolean;
  shown: boolean;
}

interface TerminalHostInfo {
  platform: string;
  shellPath: string;
}

export const terminalAPI = {
  open: (id: string, folder: string, cols: number, rows: number, replay = false) =>
    invoke<void>("project_terminal_open", {
      account: agentAccountId(),
      id,
      folder,
      cols,
      rows,
      replay,
    }),
  write: (id: string, data: string) => invoke<void>("project_terminal_write", { id, data }),
  resize: (id: string, cols: number, rows: number) =>
    invoke<void>("project_terminal_resize", { id, cols, rows }),
  close: (id: string) => invoke<void>("project_terminal_close", { id }),
  list: () => invoke<KeptTerminal[]>("project_terminal_list"),
  hostInfo: () => invoke<TerminalHostInfo>("project_terminal_host_info"),
};
