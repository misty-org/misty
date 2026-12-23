import { createContext } from "react";
import type { Terminal } from "@xterm/xterm";

export const TerminalDraftAccess = createContext<{
  scope: string;
  preview(getTerminal: () => Terminal | null, selection: string): void;
} | null>(null);
