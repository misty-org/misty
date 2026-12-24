import { create } from "zustand";
import { persist } from "zustand/middleware";
import { hasEngine } from "../../modules/session";
import {
  keepStorageAccount,
  nameStorageAccount,
  removeStorageAccount,
  signInToStorage,
  storageAccounts,
  type AccountDetails,
  type StorageAccount,
  type StorageService,
} from "../../modules/session/storage";
import { saved } from "@/model/account_saved";
import { keptOnPhone } from "@/model/kept";
import { cloudSource, openedFrom } from "./cloud_source";
import { endCopies } from "./copy_list";
import { useFiles } from "./files_store";
import { forgetKept } from "./kept_items";
import { forgetFolders } from "./known_folders";
import { forgetOpened } from "./phone_cache";
import { root } from "./phone/paths";
import { forgetPins } from "./pins";
import { forgetTrashed } from "./removing";
import { storagePlaceId, type FilePlace, type FileSource } from "./source";
import { forgetTransfers } from "./transfers";

/**
 * Which Misty account each storage account belongs to, as several people's accounts can be on one phone. The secure
 * storage holds them all, and only the open account's are shown. One without an owner goes to whoever opens it next.
 */
const useOwners = create<{ owners: Record<string, string> }>()(persist(() => ({ owners: {} }), { name: "storage-owners", storage: keptOnPhone("phone") }));
const own = (id: string) => {
  const me = saved.account?.id;
  if (me && !useOwners.getState().owners[id]) useOwners.setState(({ owners }) => ({ owners: { ...owners, [id]: me } }));
};
const isMine = (id: string) => useOwners.getState().owners[id] === saved.account?.id;

/** The storage accounts on this phone. They are nobody else's: not on the person's computers, nor on Misty's server. */
export const useStorage = create<{ /** Unknown until the secure storage was asked. */ accounts?: StorageAccount[] }>(() => ({}));

const sources = new Map<string, { account: StorageAccount; source: FileSource }>();

export async function loadStorage() {
  if (!hasEngine) return;
  const all = await storageAccounts();
  for (const { id } of all) own(id);
  useStorage.setState({ accounts: all.filter(({ id }) => isMine(id)) });
}

export const storagePlace = ({ id, name }: StorageAccount): FilePlace => ({ id: storagePlaceId(id), kind: "storage", name, root });

export function storageSource(place: FilePlace): FileSource | undefined {
  const account = useStorage.getState().accounts?.find(({ id }) => storagePlaceId(id) === place.id);
  if (!account) return undefined;
  const known = sources.get(account.id);
  if (known?.account === account) return known.source;
  const source = cloudSource(account);
  sources.set(account.id, { account, source });
  return source;
}

const put = (account: StorageAccount) => {
  own(account.id);
  useStorage.setState(({ accounts = [] }) => ({
    accounts: accounts.some(({ id }) => id === account.id) ? accounts.map((item) => (item.id === account.id ? account : item)) : [...accounts, account],
  }));
};

/** Another address or folder of an account holds other files, so nothing that was read before counts. */
function changed(account: StorageAccount) {
  const placeId = storagePlaceId(account.id);
  forgetFolders((id) => id === placeId);
  put(account);
  useFiles.getState().changed(placeId);
  return account;
}

export const signIn = async (service: StorageService, name = "", id?: string) => changed(await signInToStorage(service, name, id));
export const keepAccount = async (details: AccountDetails) => changed(await keepStorageAccount(details));
export const nameAccount = async (id: string, name: string) => put(await nameStorageAccount(id, name));

/** Takes an account off this phone, with everything that was read from it. Changes that weren't saved there yet stay on this phone. */
export async function removeAccount(id: string) {
  await removeStorageAccount(id);
  useOwners.setState(({ owners }) => ({ owners: Object.fromEntries(Object.entries(owners).filter(([key]) => key !== id)) }));
  const gone = (placeId: string) => placeId === storagePlaceId(id);
  endCopies(gone);
  sources.delete(id);
  useStorage.setState(({ accounts }) => ({ accounts: accounts?.filter((account) => account.id !== id) }));
  forgetTrashed(gone);
  forgetFolders(gone);
  forgetPins(gone);
  forgetKept(gone);
  forgetTransfers(gone);
  useFiles.getState().forgetViews(gone);
  forgetOpened(openedFrom(id));
}
