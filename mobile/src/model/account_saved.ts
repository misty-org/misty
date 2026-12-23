import { File, Paths } from "expo-file-system";
import type { Account, NotifyFor, SetupStep, Status } from "./account_types";

/** What this phone remembers between launches. The key and the tokens aren't here: the engine keeps them in the keychain. */
export type Saved = {
  server?: string;
  theme?: "system" | "light" | "dark";
  notifyFor?: NotifyFor;
  account?: Account;
  status?: Status;
  /** Setting up goes on where it was if Misty was closed halfway. */
  setup?: SetupStep[];
  /** Development builds can show the sample account instead of a real one. */
  sample?: boolean;
};

const file = new File(Paths.document, "account.json");
/** Everything the server holds about the account, for the share sheet. It goes when the account leaves this phone. */
export const exported = new File(Paths.cache, "misty-export.json");

function read(): Saved {
  try {
    const saved = JSON.parse(file.textSync()) as Saved;
    // An update can move the app's folders, so only the picture's name still holds.
    const picture = saved.account?.picture && new File(Paths.cache, "people", saved.account.picture.split("/").pop() ?? "");
    if (saved.account) saved.account.picture = picture && picture.exists ? picture.uri : undefined;
    return saved;
  } catch {
    return {};
  }
}

export let saved = read();

export function save(change: Partial<Saved>) {
  saved = { ...saved, ...change };
  try {
    // Written before anything else happens, so two quick changes can't land in the wrong order.
    file.writeSync(JSON.stringify(saved));
  } catch {
    // It is asked for again next time.
  }
}
