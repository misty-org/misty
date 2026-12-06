import { useEffect } from "react";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

const turnsEvent = "project-turns";

interface TurnsView {
  connected: boolean;
  paused: string[];
}

interface ProjectTurns extends TurnsView {
  started: boolean;
  start(): void;
  dismiss(conversationId: string): void;
}

export const useProjectTurns = create<ProjectTurns>((set, get) => ({
  connected: true,
  paused: [],
  started: false,
  start() {
    if (get().started || !hasTauriInternals()) return;
    set({ started: true });
    void listen<TurnsView>(turnsEvent, ({ payload }) =>
      set({ connected: payload.connected, paused: payload.paused }),
    );
    void invoke<TurnsView>("project_turns_state")
      .then((view) => set({ connected: view.connected, paused: view.paused }))
      .catch(() => undefined);
  },
  dismiss(conversationId) {
    set((state) => ({ paused: state.paused.filter((id) => id !== conversationId) }));
    void invoke("project_turn_dismiss", { conversation: conversationId }).catch(() => undefined);
  },
}));

export function usePausedTurn(conversationId: string | undefined) {
  useEffect(() => useProjectTurns.getState().start(), []);
  const paused = useProjectTurns(
    (state) => Boolean(conversationId) && state.paused.includes(conversationId ?? ""),
  );
  const connected = useProjectTurns((state) => state.connected);
  return { paused, connected };
}
