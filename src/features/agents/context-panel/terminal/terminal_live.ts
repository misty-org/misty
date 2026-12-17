import type { TerminalPresentation } from "@misty/ui";
import { create } from "zustand";
import type { TerminalState } from "./terminal_api";

interface TerminalLive {
  byId: Record<string, TerminalState>;
}

export const useTerminalLive = create<TerminalLive>(() => ({ byId: {} }));

// The two local viewers mount independently. Keep only the presentation
// preference for their live pane, never a transcript, folder or command.
type Preference = { scope: string; agent?: string; mode: TerminalPresentation };
export const useTerminalPresentation = create<Record<string, Preference>>(() => ({}));

function forgetPresentation(id: string) {
  const { [id]: previous, ...rest } = useTerminalPresentation.getState();
  if (previous) useTerminalPresentation.setState(rest, true);
}

export function choosePresentation(
  scope: string,
  id: string,
  owner: TerminalState | undefined,
  mode: TerminalPresentation,
) {
  if (useTerminalLive.getState().byId[id] !== owner || (mode === "chat" && !owner?.agent)) return;
  if (mode === "auto") forgetPresentation(id);
  else
    useTerminalPresentation.setState({
      [id]: { scope, agent: mode === "chat" ? (owner?.agent ?? undefined) : undefined, mode },
    });
}

export function receiveTerminalState(state: TerminalState): void {
  const prior = useTerminalPresentation.getState()[state.id];
  if (prior?.agent && state.agent !== prior.agent) forgetPresentation(state.id);
  useTerminalLive.setState((live) => ({ byId: { ...live.byId, [state.id]: state } }));
}

export function forgetTerminalState(id: string): void {
  forgetPresentation(id);
  const { [id]: gone, ...rest } = useTerminalLive.getState().byId;
  if (gone) useTerminalLive.setState({ byId: rest });
}
