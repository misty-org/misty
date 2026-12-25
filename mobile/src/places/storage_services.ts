import { phoneWord } from "@/shell/this_phone";
import type { StorageAccount, StorageClients, StorageService } from "../../modules/session/storage";

export type StorageField = { key: string; label: string; secret?: boolean; /** Kept with the secrets, but no secret to read on the screen. */ readable?: boolean; optional?: boolean; placeholder?: string; /** Takes several lines, as a key does. */ long?: boolean; hint?: string };
/** The details a service's own console gives, without which nobody can sign in there. */
export type StorageClient = { id: Exclude<keyof StorageClients, "gdriveSecretSaved">; label: string; how: string; secret?: boolean };
type Service = {
  title: string;
  /** What else it covers. */
  line?: string;
  fields: StorageField[];
  client?: StorageClient;
  rootPlaceholder?: string;
};

const password: StorageField = { key: "password", label: "Password", secret: true, optional: true };

export const storageServices: Record<StorageService, Service> = {
  gdrive: {
    title: "Google Drive",
    fields: [],
    client: {
      id: "gdriveClientId",
      label: "Client ID",
      how: "In Google Cloud Console, turn on the Google Drive API and create an OAuth client of the Desktop app type.",
      secret: true,
    },
  },
  onedrive: {
    title: "OneDrive",
    fields: [],
    client: {
      id: "onedriveClientId",
      label: "Application ID",
      how: "In the Microsoft Entra admin center, register an app with the mobile and desktop redirect http://localhost/callback.",
    },
  },
  dropbox: {
    title: "Dropbox",
    fields: [],
    client: {
      id: "dropboxClientId",
      label: "App key",
      how: "In the Dropbox App Console, create an app that can read and write files, with the redirect http://127.0.0.1:53682/callback.",
    },
  },
  s3: {
    title: "S3",
    line: "Also R2, B2, Wasabi and MinIO",
    fields: [
      { key: "bucket", label: "Bucket" },
      { key: "region", label: "Region", optional: true, placeholder: "auto" },
      { key: "endpoint", label: "Endpoint", optional: true, placeholder: "For R2, B2, Wasabi or MinIO" },
      { key: "access_key_id", label: "Access key", secret: true },
      { key: "secret_access_key", label: "Secret key", secret: true },
    ],
  },
  webdav: {
    title: "WebDAV",
    line: "A NAS or server",
    fields: [{ key: "endpoint", label: "Address", placeholder: "https://nas.local:5006" }, { key: "username", label: "User", secret: true, readable: true, optional: true }, password],
  },
  sftp: {
    title: "SFTP",
    line: "A NAS or server",
    rootPlaceholder: "Your home folder",
    fields: [
      { key: "endpoint", label: "Address", placeholder: "ssh://nas.local:22" },
      { key: "user", label: "User" },
      password,
      { key: "private_key", label: "Private key", secret: true, optional: true, long: true, hint: "Paste the whole key to use it instead of a password." },
      { key: "passphrase", label: "Key passphrase", secret: true, optional: true },
    ],
  },
};

export const serviceOrder: readonly StorageService[] = ["gdrive", "onedrive", "dropbox", "s3", "webdav", "sftp"];
/** What is deleted there waits in the service's own trash. Elsewhere it is gone for good. */
export const keepsTrash = (service: StorageService) => Boolean(storageServices[service].client);

/** Whose account it is and which folder of it is open. */
export const accountLine = ({ account, root }: StorageAccount) => [account, root].filter(Boolean).join(", ") || undefined;

/** What removing an account asks first. */
export function removalOf({ name, service }: StorageAccount) {
  const { title, client } = storageServices[service];
  return {
    title: client ? `Sign out of ${name}?` : `Remove ${name}?`,
    body: `It leaves Files, and this ${phoneWord} forgets its sign-in. The files stay in ${title}.`,
    confirm: client ? "Sign out" : "Remove",
  };
}
