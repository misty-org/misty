import { Uniwind } from "uniwind";
import { create } from "zustand";
import { hasEngine } from "../../modules/session";
import * as sample from "./account_sample";
import { save, saved, type Saved } from "./account_saved";
import { serverClient, Unreachable } from "./account_server";
import type { Account, AccountClient, AccountComputer, BlockedPerson, NotifyFor, PushPermission, Session, SetupStep, Status, Stop } from "./account_types";
import { apiOf, mistyCloud } from "./servers";

/** A development build can show the sample account, and one made before the sign-in engine has nothing else. */
export const isSample = __DEV__ && (!hasEngine || Boolean(saved.sample));

export const client: AccountClient = isSample
  ? sample.sampleClient
  : serverClient({
      api: () => apiOf(useAccount.getState().server),
      // On the way in there is no account yet, and the page itself says what is wrong.
      stopped: (stop) => (useAccount.getState().account || stop === "update") && useAccount.setState({ stop }),
    });

export type Theme = NonNullable<Saved["theme"]>;

type Store = {
  /** Nobody is signed in without one. */
  account?: Account;
  setup: SetupStep[];
  stop?: Stop;
  /** Said once on the welcome page, such as when a deleted account will be gone. */
  farewell?: string;
  server: string;

  status: Status;
  theme: Theme;
  notifyFor: NotifyFor;
  push: PushPermission;
  /** Not here until the server has said. */
  computers?: AccountComputer[];
  sessions?: Session[];
  blocked?: BlockedPerson[];

  /** Lets someone in, with whatever is left to set up first. */
  signedIn: (account: Account) => Promise<void>;
  /** Hears from the server how the account is, as Misty opens and each time it comes back. */
  check: () => Promise<void>;
  setupDone: (step: SetupStep) => void;
  /** Forgets the account on this phone. */
  forget: (farewell?: string) => void;
  setAccount: (account: Account) => void;
  setTheme: (theme: Theme) => void;
  loadComputers: () => Promise<void>;
  loadSessions: () => Promise<void>;
  loadBlocked: () => Promise<void>;
};

const quiet = { showing: "online", text: "" } as const;
const signedOut = { account: undefined, setup: [], stop: undefined, computers: undefined, sessions: undefined, blocked: undefined, status: quiet, notifyFor: "mentions" as const, push: "unasked" as const };
const start = isSample ? { account: sample.account, status: sample.status, notifyFor: sample.notifyFor, push: sample.push } : saved;

/** Whether the server has answered since Misty opened. After that, a lost connection doesn't cover the app. */
let reached = false;

/** The account, and this phone's own settings. */
export const useAccount = create<Store>((set, get) => {
  /** What goes with the account. A page shows what it has until this comes. */
  const loadRest = () =>
    Promise.allSettled([
      client.status().then((status) => set({ status })),
      client.mayNotify().then((push) => set({ push })),
      get().loadComputers(),
    ]);
  return {
    account: start.account,
    setup: (!isSample && saved.setup) || [],
    server: saved.server ?? mistyCloud,
    status: start.status ?? quiet,
    theme: saved.theme ?? "system",
    notifyFor: start.notifyFor ?? "mentions",
    push: isSample ? sample.push : "unasked",
    signedIn: async (account) => {
      const [needs, push] = await Promise.all([client.needs().catch(() => []), client.mayNotify()]);
      reached = true;
      // Someone else's lists must not show while theirs are on the way.
      if (account.id !== get().account?.id) set({ ...signedOut, notifyFor: get().notifyFor });
      set({ account, push, setup: [...needs, ...(push === "unasked" ? (["notifications"] as const) : [])], farewell: undefined, stop: undefined });
      void loadRest();
      // The choice belongs to this phone, and the server has only just met it.
      void client.setNotifyFor(get().notifyFor).catch(() => undefined);
    },
    check: async () => {
      if (!get().account || get().stop === "expired") return;
      try {
        const account = await client.account();
        reached = true;
        // They may have signed out while it was on its way.
        if (!get().account) return;
        set({ account, stop: undefined });
        void loadRest();
      } catch (error) {
        if (error instanceof Unreachable && !reached && get().account) set({ stop: "unreachable" });
        throw error;
      }
    },
    setupDone: (step) => set((state) => ({ setup: state.setup.filter((item) => item !== step) })),
    forget: (farewell) => set({ ...signedOut, farewell }),
    setAccount: (account) => set({ account }),
    setTheme: (theme) => {
      Uniwind.setTheme(theme);
      set({ theme });
    },
    loadComputers: async () => set({ computers: await client.computers() }),
    loadSessions: async () => set({ sessions: await client.sessions() }),
    loadBlocked: async () => set({ blocked: await client.blocked() }),
  };
});

let last = useAccount.getState().account;
if (saved.theme) Uniwind.setTheme(saved.theme);
useAccount.subscribe((state, before) => {
  last = state.account ?? last;
  const { server, theme, notifyFor, account, status, setup } = state;
  if (server !== before.server || theme !== before.theme) save({ server, theme });
  const changed = account !== before.account || status !== before.status || notifyFor !== before.notifyFor || setup !== before.setup;
  if (!isSample && changed) save({ account, status, notifyFor, setup });
});

/** The account on a page that only opens once someone is signed in. It outlives signing out until the page is gone. */
export function useMe(): Account {
  const account = useAccount((state) => state.account) ?? last;
  if (!account) throw new Error("Nobody is signed in.");
  return account;
}
