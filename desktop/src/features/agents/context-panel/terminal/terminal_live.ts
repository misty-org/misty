import { create } from "zustand";
import type { TerminalState } from "./terminal_api";

interface TerminalLive {
  byId: Record<string, TerminalState>;
}

export const useTerminalLive = create<TerminalLive>(() => ({ byId: {} }));

export function receiveTerminalState(state: TerminalState): void {
  useTerminalLive.setState((live) => ({ byId: { ...live.byId, [state.id]: state } }));
}

export function forgetTerminalState(id: string): void {
  const { [id]: gone, ...rest } = useTerminalLive.getState().byId;
  if (gone) useTerminalLive.setState({ byId: rest });
}
