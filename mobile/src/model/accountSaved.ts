import { File, Paths } from "expo-file-system";
import type { Account, SetupStep, Status } from "./accountTypes";

/** An account this phone is signed in to, as it was when it was last open. */
export type SavedAccount = {
  server: string;
  account: Account;
  status?: Status;
  /** Setting up goes on where it was if Misty was closed halfway. */
  setup?: SetupStep[];
};

/** What this phone remembers between launches. The key and the tokens aren't here: the engine keeps them in the keychain. */
export type Saved = Partial<SavedAccount> & {
  theme?: "system" | "light" | "dark";
  /** Whether the open account's other devices have yet to confirm this phone. */
  unconfirmed?: boolean;
  /** The accounts that aren't open now. The one that was open last comes first. */
  others?: SavedAccount[];
  /** Accounts whose server couldn't be told yet that this phone doesn't want their notifications. */
  stillTold?: { server: string; id: string }[];
};

const file = new File(Paths.document, "account.json");
/** Everything the server holds about the account, for the share sheet. It goes when the account leaves this phone. */
export const exported = new File(Paths.cache, "misty-export.json");

/** An update can move the app's folders, so only the picture's name still holds. */
function found(uri: string | undefined) {
  const picture = uri && new File(Paths.cache, "people", uri.split("/").pop() ?? "");
  return picture && picture.exists ? picture.uri : undefined;
}

function read(): Saved {
  try {
    const saved = JSON.parse(file.textSync()) as Saved;
    for (const account of [saved.account, ...(saved.others ?? []).map((other) => other.account)]) {
      if (!account) continue;
      account.picture = found(account.picture);
      account.banner = found(account.banner);
    }
    return saved;
  } catch {
    return {};
  }
}

export let saved = read();
/** Misty is about to start with another account, so nothing about this one may be written over it. */
let sealed = false;

export function save(change: Partial<Saved>) {
  if (sealed) return;
  saved = { ...saved, ...change };
  try {
    // Written before anything else happens, so two quick changes can't land in the wrong order.
    file.writeSync(JSON.stringify(saved));
  } catch {
    // It is asked for again next time.
  }
}

/** Puts the open account beside the others and takes out `next`, if there is one. Misty opens with it from its next start. */
export function saveSwitch(next?: SavedAccount) {
  const { server, account, status, setup, others = [] } = saved;
  const rest = others.filter((other) => other.account.id !== next?.account.id && other.account.id !== account?.id);
  save({
    server: next?.server ?? server,
    account: next?.account,
    status: next?.status,
    setup: next?.setup,
    // Asked again as Misty opens.
    unconfirmed: undefined,
    others: server && account && account.id !== next?.account.id ? [{ server, account, status, setup }, ...rest] : rest,
  });
  sealed = true;
}
