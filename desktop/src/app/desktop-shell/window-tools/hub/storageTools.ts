import { disk, sourcesAPI, type Source } from "@features/files/access";
import {
  isStorage,
  serviceNamed,
  services,
  type StorageService,
} from "@features/files/settings/storageServices";
import { dateOf, has, ownerPlace, text, waitFor, type Input } from "./shared";

const whereOf = (source: Source) =>
  isStorage(source)
    ? {
        service: serviceNamed(source.origin.service as StorageService).title,
        account: source.origin.account,
        folder: source.origin.root,
      }
    : { folder: source.origin.type === "local" ? source.origin.path : "" };

/** A place without the options of its connection. */
const shown = (source: Source) => ({
  id: source.id,
  name: source.name,
  kind: source.kind,
  ...whereOf(source),
  state: source.availability,
  searchContents: source.contents,
  keepVersions: Boolean(source.versions),
  files: source.records,
  bytes: source.bytes,
  lastRead: dateOf(source.indexedAt),
});

async function sourceOf(input: Input): Promise<Source> {
  const id = text(input.storageId);
  const source = (await sourcesAPI.places()).sources.find((item) => item.id === id);
  if (!source) throw new Error("There is no such place or storage. Look with storage_list.");
  return source;
}

const NO_FOLDER = `The owner hasn't chosen a folder for backups. ${ownerPlace("files-backups")}`;

export const storageTools = {
  async list() {
    const [{ sources, volumes }, access] = await Promise.all([
      sourcesAPI.places(),
      disk.granted().catch(() => null),
    ]);
    return {
      storage: sources.map(shown),
      drives: volumes.map(({ name, mount, kind, total, free, readOnly }) => ({
        name,
        mount,
        kind,
        total,
        free,
        readOnly,
      })),
      canConnect: services.map(({ label }) => label),
      connecting: `Only the owner connects storage, since it takes a sign-in or a key. ${ownerPlace("storage")}`,
      ...(access === "off"
        ? { note: `Files isn't allowed to open this computer yet. ${ownerPlace("files-access")}` }
        : {}),
    };
  },

  async update(input: Input) {
    const name = text(input.name);
    const change = {
      ...(name ? { name } : {}),
      ...(has(input, "searchContents") ? { contents: input.searchContents === true } : {}),
      ...(has(input, "keepVersions") ? { versions: input.keepVersions === true } : {}),
    };
    if (!Object.keys(change).length)
      throw new Error("Say what to change: name, searchContents or keepVersions.");
    const source = await sourceOf(input);
    if (change.versions && isStorage(source))
      throw new Error("Misty keeps earlier versions only of folders on this computer.");
    return shown(await sourcesAPI.set(source.id, change));
  },

  async rescan(input: Input) {
    const { id, name } = await sourceOf(input);
    const { finished } = await waitFor(sourcesAPI.rescan(id));
    return finished
      ? { name, read: true }
      : { name, note: "It is still being read. storage_list shows when it is done." };
  },

  async disconnect(input: Input) {
    const source = await sourceOf(input);
    await sourcesAPI.remove(source.id);
    return {
      disconnected: source.name,
      note: isStorage(source)
        ? "Its files stay there. Only the owner can connect it again."
        : "The folder and its files stay where they are.",
    };
  },

  async backups() {
    const { folder, daily, versions, lastAt } = await disk.backupSettings();
    return {
      folder,
      daily,
      keepVersions: versions,
      last: dateOf(lastAt),
      ...(folder ? {} : { note: NO_FOLDER }),
      restoring: `Only the owner puts a backup back. ${ownerPlace("files-backups")}`,
    };
  },

  async setBackups(input: Input) {
    if (!has(input, "daily") && !has(input, "keepVersions"))
      throw new Error("Say what to change: daily, keepVersions or both.");
    const settings = await disk.backupSettings();
    if (input.daily === true && !settings.folder) throw new Error(NO_FOLDER);
    const saved = await disk.setBackupSettings({
      ...settings,
      ...(has(input, "daily") ? { daily: input.daily === true } : {}),
      ...(has(input, "keepVersions") ? { versions: input.keepVersions === true } : {}),
    });
    return { folder: saved.folder, daily: saved.daily, keepVersions: saved.versions };
  },

  async backUp() {
    const { folder } = await disk.backupSettings();
    if (!folder) throw new Error(NO_FOLDER);
    const { finished } = await waitFor(disk.backUpNow());
    return finished
      ? { backedUp: true, folder }
      : { note: "The backup is still running. storage_backups shows when it is done." };
  },
};
