import {
  createSharedBuildWorkApi,
  sharedHereEveryMs,
  type SharedBuildDoes,
  type SharedBuildTogether,
} from "@misty/work/spaces/shared_build_work";
import { useCallback, useEffect, useRef } from "react";
import { AppState } from "react-native";
import { create } from "zustand";
import { ownerServer } from "./owner_server";
import { newId } from "./turn_events";

const api = createSharedBuildWorkApi(ownerServer);

type State = {
  bySession: Record<string, SharedBuildTogether>;
  load: (sessionId: string) => Promise<void>;
  reset: () => void;
};

/** Who is in a shared Build chat, what they did and what waits. Kept in memory only. */
export const useSharedBuildWork = create<State>((set) => ({
  bySession: {},
  load: async (sessionId) => {
    const together = await api.together(sessionId).catch(() => undefined);
    if (together) set(({ bySession }) => ({ bySession: { ...bySession, [sessionId]: together } }));
  },
  reset: () => set({ bySession: {} }),
}));

/** Follows a shared chat while its screen is open. `present` tells the others that this person looks at it. */
export function useTogether(sessionId: string, enabled: boolean, present: boolean) {
  const together = useSharedBuildWork((state) => state.bySession[sessionId]);
  const typing = useRef({ until: 0, told: false });

  useEffect(() => {
    if (!enabled) return;
    const { load } = useSharedBuildWork.getState();
    const look = () => {
      if (AppState.currentState !== "active") return;
      if (present) {
        const types = typing.current.until > Date.now();
        typing.current.told = types;
        void api.here(sessionId, true, types).catch(() => undefined);
      }
      void load(sessionId);
    };
    look();
    const again = setInterval(look, sharedHereEveryMs);
    const state = AppState.addEventListener("change", look);
    return () => {
      clearInterval(again);
      state.remove();
      if (present) void api.here(sessionId, false, false).catch(() => undefined);
    };
  }, [enabled, present, sessionId]);

  const typed = useCallback(
    (draft: string) => {
      const types = Boolean(draft.trim());
      const now = Date.now();
      const again = types && typing.current.told && now > typing.current.until - 2_000;
      typing.current.until = types ? now + 6_000 : 0;
      if (types === typing.current.told && !again) return;
      typing.current.told = types;
      void api.here(sessionId, true, types).catch(() => undefined);
    },
    [sessionId],
  );

  /** Throws when it didn't reach the server. What the owner's computer makes of it shows in the list. */
  const act = useCallback(
    async (does: SharedBuildDoes) => {
      try {
        await api.act(sessionId, newId(), does);
      } finally {
        void useSharedBuildWork.getState().load(sessionId);
      }
    },
    [sessionId],
  );

  return { together, typed, act };
}
