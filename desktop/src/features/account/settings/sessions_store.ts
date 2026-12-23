import { create } from "zustand";
import { accountAPI } from "@/features/account/api/api";
import type { AccountSessionRow } from "@/features/account/api/account_types";
import { errorText } from "@/shared/lib/format";
import { accountResets } from "@/features/account/account_seams";

interface SessionsState {
  sessions: AccountSessionRow[] | null;
  error: string;
  load: () => Promise<AccountSessionRow[] | null>;
  signOut: (id: string) => Promise<void>;
  signOutOthers: () => Promise<number>;
  reset: () => void;
}

const sorted = (sessions: AccountSessionRow[]) =>
  [...sessions].sort(
    (a, b) =>
      Number(b.current) - Number(a.current) ||
      Date.parse(b.last_used_at) - Date.parse(a.last_used_at),
  );

let loading: Promise<AccountSessionRow[] | null> | null = null;
let accountGeneration = 0;
let requestGeneration = 0;

function invalidateList() {
  requestGeneration++;
  loading = null;
}

export const useSessionsStore = create<SessionsState>((set, get) => ({
  sessions: null,
  error: "",
  load: () => {
    if (loading) return loading;
    const request = requestGeneration;
    return (loading = accountAPI
      .sessions()
      .then(({ sessions }) => {
        if (request !== requestGeneration) return null;
        const next = sorted(sessions);
        set({ sessions: next, error: "" });
        return next;
      })
      .catch((error: unknown) => {
        if (request === requestGeneration) set({ error: errorText(error) });
        return null;
      })
      .finally(() => {
        if (request === requestGeneration) loading = null;
      }));
  },
  signOut: async (id) => {
    const owner = accountGeneration;
    await accountAPI.signOutSession(id);
    if (owner !== accountGeneration) throw Error("The signed-in account changed.");
    invalidateList();
    set((state) => ({ sessions: state.sessions?.filter((session) => session.id !== id) ?? null }));
    void get().load();
  },
  signOutOthers: async () => {
    const owner = accountGeneration;
    const { signed_out } = await accountAPI.signOutOtherSessions();
    if (owner !== accountGeneration) throw Error("The signed-in account changed.");
    invalidateList();
    set((state) => ({ sessions: state.sessions?.filter((session) => session.current) ?? null }));
    void get().load();
    return signed_out;
  },
  reset: () => {
    accountGeneration++;
    invalidateList();
    set({ sessions: null, error: "" });
  },
}));

accountResets.listen(() => {
  useSessionsStore.getState().reset();
});
