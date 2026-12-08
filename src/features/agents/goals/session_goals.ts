import { create } from "zustand";

export const MOST_TURNS = 8;

interface SessionGoal {
  text: string;
  turns: number;
  kind?: "goal" | "loop" | "guided";
  times?: number;
}

export const useSessionGoals = create<{
  goals: Record<string, SessionGoal>;
  set(conversationId: string, text: string, kind?: SessionGoal["kind"], times?: number): void;
  clear(conversationId: string): void;
  count(conversationId: string): void;
  move(from: string, to: string): void;
}>((set, get) => ({
  goals: {},
  set: (conversationId, text, kind = "goal", times) =>
    set({
      goals: { ...get().goals, [conversationId]: { text: text.trim(), turns: 0, kind, times } },
    }),
  clear: (conversationId) => {
    const goals = { ...get().goals };
    delete goals[conversationId];
    set({ goals });
  },
  move: (from, to) => {
    const goal = get().goals[from];
    if (!goal || get().goals[to]) return;
    const goals = { ...get().goals, [to]: goal };
    delete goals[from];
    set({ goals });
  },
  count: (conversationId) => {
    const goal = get().goals[conversationId];
    if (goal)
      set({ goals: { ...get().goals, [conversationId]: { ...goal, turns: goal.turns + 1 } } });
  },
}));
