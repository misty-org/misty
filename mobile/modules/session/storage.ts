import { closePage, openPage, pathOf, start } from "./index";

/** Files' storage accounts. The native side signs in and moves the files itself, so no password, key or token comes back here. */
export type StorageService = "gdrive" | "onedrive" | "dropbox" | "s3" | "webdav" | "sftp";
export type StorageAccount = {
  id: string;
  service: StorageService;
  name: string;
  /** Whose it is there, as the service says it. */
  account: string;
  root: string;
  options: Record<string, string>;
};
/** The person's own app registrations. Google's secret is only ever said to be there. */
export type StorageClients = { gdriveClientId: string; onedriveClientId: string; dropboxClientId: string; gdriveSecretSaved: boolean };
export type StorageClientsChange = Partial<Omit<StorageClients, "gdriveSecretSaved"> & { gdriveClientSecret: string }>;
/** Something in a storage. Its path starts without a slash. */
export type Stored = { path: string; name: string; folder: boolean; size: number; modified: number; onlineOnly?: boolean };
export type Seen = Pick<Stored, "path" | "folder" | "size" | "modified">;
export type ServerKey = { host: string; port: number; algorithm: string; fingerprint: string; key: string; standing: "known" | "unknown" | "changed" };
export type AccountDetails = Pick<StorageAccount, "service" | "name" | "root" | "options"> & { place?: string; secrets: Record<string, string> };

const ask = async <Value>(what: Record<string, unknown>, signal?: AbortSignal) =>
  (await start<{ result: Value }>({ do: "storage", ...what }, signal)).result;

export const storageAccounts = () => ask<StorageAccount[]>({ ask: "places" });
export const storageClients = () => ask<StorageClients>({ ask: "clients" });
export const setStorageClients = (clients: StorageClientsChange) => ask<StorageClients>({ ask: "setClients", clients });
/** Adds an account with an address, or changes `place`. A secret left out stays as it is. */
export const keepStorageAccount = (details: AccountDetails) => ask<StorageAccount>({ ask: "keep", ...details });
export const nameStorageAccount = (place: string, name: string) => ask<StorageAccount>({ ask: "name", place, name });
export const removeStorageAccount = (place: string) => ask<null>({ ask: "remove", place });
export const serverKey = (endpoint: string) => ask<ServerKey>({ ask: "serverKey", endpoint });
export const trustServer = ({ host, port, key }: ServerKey) => ask<null>({ ask: "trust", host, port, key });

/**
 * Signs in on the service's own page, over the app. Closing that page gives the sign-in up, unless the service has
 * answered by then. With `place` it renews that account.
 */
export async function signInToStorage(service: StorageService, name: string, place?: string): Promise<StorageAccount> {
  const page = await ask<string>({ ask: "signIn", service });
  const turn = new AbortController();
  let done = false;
  const signedIn = ask<StorageAccount>({ ask: "signedIn", place, name }, turn.signal).finally(() => {
    done = true;
    closePage();
  });
  const shown = openPage(page).then(
    async () => {
      if (!done && !(await ask<boolean>({ ask: "heard" }))) turn.abort();
    },
    (cause: unknown) => {
      turn.abort();
      throw cause;
    },
  );
  const [account] = await Promise.all([signedIn, shown]);
  return account;
}

export const storedIn = (place: string, path: string, signal?: AbortSignal) => ask<Stored[]>({ ask: "list", place, path }, signal);
export const lookAt = (place: string, path: string) => ask<Stored>({ ask: "look", place, path });
export const makeStorageFolder = (place: string, into: string, name: string) => ask<Stored>({ ask: "makeFolder", place, into, name });
export const renameStored = (place: string, path: string, name: string, folder: boolean) => ask<Stored>({ ask: "rename", place, path, name, folder });
export const deleteStored = (place: string, path: string, folder: boolean) => ask<null>({ ask: "delete", place, path, folder });
export const moveStored = (place: string, from: string, to: string, over?: Seen) => ask<Stored>({ ask: "move", place, from, to, over });
export const removeCopied = (place: string, copied: Seen[]) => ask<null>({ ask: "removeCopied", place, copied });

/** Something in a storage's trash. `path` is where it was, or empty where the storage doesn't say. */
export type StoredTrash = { id: string; name: string; path: string; folder: boolean; size: number; trashedAt: number };
/** Nothing where only the service's own page shows its trash. */
export const trashedIn = (place: string) => ask<StoredTrash[] | null>({ ask: "trashed", place });
/** Brings an item back to a free `to`. A drive knows itself where it was. */
export const untrash = (place: string, id: string, to: string) => ask<null>({ ask: "untrash", place, id, to });
/** Deletes an item in the trash for good. */
export const deleteTrashed = (place: string, id: string, folder: boolean) => ask<null>({ ask: "deleteTrashed", place, id, folder });

let transfers = 0;
/** Asks how far a transfer is for as long as it goes on. `work` is what it does, under the name it is given. */
export async function followed<Value>(work: (transfer: string) => Promise<Value>, progress?: (done: number, total: number) => void) {
  const transfer = `${Date.now()}-${++transfers}`;
  let asking = false;
  const timer = progress && setInterval(() => {
    if (asking) return;
    asking = true;
    void ask<[number, number] | null>({ ask: "progress", transfer })
      .then((far) => far && progress(...far), () => undefined)
      .finally(() => (asking = false));
  }, 250);
  try {
    return await work(transfer);
  } finally {
    clearInterval(timer);
  }
}

/** Writes a file's contents to an address on this phone. */
export const fetchStored = (place: string, path: string, to: string, progress?: (done: number, total: number) => void, signal?: AbortSignal) =>
  followed((transfer) => ask<Stored>({ ask: "fetch", place, path, to: pathOf(to), transfer }, signal), progress);
/** Sends a file from this phone to a free name, or in the place of `over` while that is still what is there. */
export const sendStored = (place: string, from: string, path: string, over?: Seen, progress?: (done: number, total: number) => void, signal?: AbortSignal) =>
  followed((transfer) => ask<Stored>({ ask: "send", place, from: pathOf(from), path, over, transfer }, signal), progress);
