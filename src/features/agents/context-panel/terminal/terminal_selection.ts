// Adapted from T3 Code ThreadTerminalDrawer.tsx and lib/terminalContext.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { createContext } from "react";
import type { Terminal } from "@xterm/xterm";

export const TerminalDraftAccess = createContext<{
  scope: string;
  preview(getTerminal: () => Terminal | null, selection: string): void;
} | null>(null);
