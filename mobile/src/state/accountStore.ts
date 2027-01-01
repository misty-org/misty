import { Uniwind } from "uniwind";
import { create } from "zustand";
import * as engine from "../../modules/session";
import { save, saved, type Saved, type SavedAccount } from "./accountSaved";
import { serverClient, Unreachable } from "./accountServer";
import type {
  Account,
  AccountClient,
  AccountComputer,
  BlockedPerson,
  PushPermission,
  Session,
  SetupStep,
  Status,
  Stop,
} from "./accountTypes";
import { apiOf, mistyCloud } from "./servers";
import { startAgainAs } from "./startAgain";

export const client: AccountClient = serverClient({
  api: () => apiOf(useAccount.getState().server),
  // On the way in there is no account yet, and the page itself says what is wrong.
  unconfirmed: (unconfirmed) => {
    const { account, unconfirmed: waited, signedIn } = useAccount.getState();
    useAccount.setState({ unconfirmed });
    // Now the computers are open to it, and what they need is set up as after signing in. The computer that confirmed it
    // may be another account's, so who it is gets asked again.
    if (account && waited && !unconfirmed) void client.account().then(signedIn, () => undefined);
  },
  stopped: (stop) => (useAccount.getState().account || stop === "update") && useAccount.setState({ stop }),
});

export type Theme = NonNullable<Saved["theme"]>;

type Store = {
  /** Nobody is signed in without one. */
  account?: Account;
  /** The other accounts this phone is signed in to. */
  others: SavedAccount[];
  setup: SetupStep[];
  /** Another device of the account has yet to confirm this phone, so it can't reach the computers and agents. */
  unconfirmed: boolean;
  stop?: Stop;
  /** Said once on the welcome page, such as when a deleted account will be gone. */
  farewell?: string;
  server: string;

  status: Status;
  theme: Theme;
  push: PushPermission;
  /** Not here until the server has said. */
  computers?: AccountComputer[];
  sessions?: Session[];
  blocked?: BlockedPerson[];

  /** Lets someone in, with whatever is left to set up first. Misty starts anew if another account was open here before. */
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
const signedOut = {
  account: undefined,
  setup: [],
  stop: undefined,
  computers: undefined,
  sessions: undefined,
  blocked: undefined,
  status: quiet,
  push: "unasked" as const,
  unconfirmed: false,
};

/** Whether the server has answered since Misty opened. After that, a lost connection doesn't cover the app. */
let reached = false;
/** Whoever was open last since Misty started. */
let last = saved.account;
engine.actAs(saved.account?.id);

/** Tells the servers of accounts that were left without a connection that this phone wants nothing more of theirs. */
async function dropNotifications(open: string | undefined) {
  for (const { server, id } of saved.stillTold ?? [])
    if (id === open || (await client.dropNotifications(server, id))) save({ stillTold: saved.stillTold?.filter((item) => item.id !== id) });
}

/** The account, and this phone's own settings. */
export const useAccount = create<Store>((set, get) => {
  /** What goes with the account. A page shows what it has until this comes. */
  const loadRest = () =>
    Promise.allSettled([
      client.status().then((status) => set({ status })),
      client.mayNotify().then((push) => set({ push })),
      get().loadComputers(),
      get().loadBlocked(),
      // One that waits isn't announced to the other devices again each time Misty opens.
      get().unconfirmed ? client.lookConfirmed() : client.registerKeys(),
    ]);
  return {
    account: saved.account,
    others: saved.others ?? [],
    setup: saved.setup ?? [],
    server: saved.server ?? mistyCloud,
    status: saved.status ?? quiet,
    theme: saved.theme ?? "system",
    push: "unasked",
    unconfirmed: saved.unconfirmed ?? false,
    signedIn: async (account) => {
      const [needs, push] = await Promise.all([client.needs().catch(() => []), client.mayNotify()]);
      reached = true;
      const setup: SetupStep[] = [...needs, ...(push === "unasked" && !get().unconfirmed ? (["notifications"] as const) : [])];
      const { server, others } = get();
      // Nothing of someone else's may be left in sight, and one that is back has things kept here to be read.
      if ((last && last.id !== account.id) || others.some((other) => other.account.id === account.id)) return startAgainAs({ server, account, setup });
      set({
        account,
        push,
        setup,
        farewell: undefined,
        stop: undefined,
      });
      void loadRest();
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
        void dropNotifications(account.id);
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

if (saved.theme) Uniwind.setTheme(saved.theme);
useAccount.subscribe((state, before) => {
  last = state.account ?? last;
  const { server, theme, account, status, setup, others, unconfirmed } = state;
  if (account?.id !== before.account?.id) engine.actAs(account?.id);
  if (others !== before.others) save({ others });
  if (unconfirmed !== before.unconfirmed) save({ unconfirmed });
  if (server !== before.server || theme !== before.theme) save({ server, theme });
  const changed =
    account !== before.account ||
    status !== before.status ||
    setup !== before.setup;
  if (changed) save({ account, status, setup });
});

/** The account on a page that only opens once someone is signed in. It outlives signing out until the page is gone. */
export function useMe(): Account {
  const account = useAccount((state) => state.account) ?? last;
  if (!account) throw new Error("Nobody is signed in.");
  return account;
}
