import type { TerminalAgentId } from "./terminal_catalog";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { terminalClientId } from "./terminal_surface";

import type { TerminalPixels } from "./terminal_rendering";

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

export interface TerminalChat {
  engine: string;
  sessionId?: string;
  title: string;
  messages: { role: "user" | "assistant"; text: string }[];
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
  open: (
    id: string,
    folder: string,
    cols: number,
    rows: number,
    replay = false,
    attachOnly = false,
    modeScope?: string,
    pixels?: TerminalPixels,
  ) =>
    invoke<void>("project_terminal_open", {
      account: agentAccountId(),
      id,
      folder,
      cols,
      rows,
      replay,
      attachOnly,
      // The local Herdr viewport handles Kitty flags 7 and 31, even if
      // its first authenticated snapshot arrives after the probe deadline.
      ...(modeScope && !replay && !attachOnly && terminalClientId.test(id)
        ? { tuiKeyboard: "kitty-v1" }
        : {}),
      ...(pixels ? { pixels } : {}),
      modeScope,
    }),
  startAgent: (id: string, folder: string, modeScope: string, engine: TerminalAgentId) =>
    invoke<void>("project_terminal_agent_open", {
      account: agentAccountId(),
      id,
      folder,
      modeScope,
      engine,
    }),
  write: (id: string, data: string) => invoke<void>("project_terminal_write", { id, data }),
  resize: (id: string, cols: number, rows: number, pixels?: TerminalPixels) =>
    invoke<void>("project_terminal_resize", { id, cols, rows, ...(pixels ? { pixels } : {}) }),
  detach: (modeScope: string, id: string) =>
    invoke<void>("project_terminal_detach", { modeScope, id }),
  close: (id: string) => invoke<void>("project_terminal_close", { id }),
  scrollback: (modeScope: string, id: string) =>
    invoke<string>("project_terminal_scrollback", { modeScope, id }),
  chat: (modeScope: string, id: string) =>
    invoke<TerminalChat | null>("project_terminal_chat", { modeScope, id }),
  label: (modeScope: string, id: string, name: string) =>
    invoke<void>("project_terminal_label", { modeScope, id, name }),
  list: () => invoke<KeptTerminal[]>("project_terminal_list"),
  modeTabs: (modeScope: string) => invoke<KeptTerminal[]>("project_terminal_list", { modeScope }),
  hostInfo: () => invoke<TerminalHostInfo>("project_terminal_host_info"),
};
