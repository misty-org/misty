import type { Source } from "@/features/file-access";

export type StorageService = "gdrive" | "onedrive" | "dropbox" | "s3" | "webdav" | "sftp";

interface FieldSpec {
  key: string;
  label: string;
  secret?: boolean;
  optional?: boolean;
  placeholder?: string;
}

interface ServiceSpec {
  value: StorageService;
  /** How the list of storage says it, with what else it covers. */
  label: string;
  title: string;
  fields: FieldSpec[];
  signIn?: boolean;
  /** What is deleted there waits in its own trash. Elsewhere it is gone for good. */
  keepsTrash?: boolean;
  rootPlaceholder?: string;
}

export const services: ServiceSpec[] = [
  {
    value: "s3",
    label: "S3 or S3-compatible",
    title: "S3",
    fields: [
      { key: "bucket", label: "Bucket" },
      { key: "region", label: "Region", optional: true, placeholder: "auto" },
      {
        key: "endpoint",
        label: "Endpoint",
        optional: true,
        placeholder: "For R2, B2, Wasabi or MinIO",
      },
      { key: "access_key_id", label: "Access key", secret: true },
      { key: "secret_access_key", label: "Secret key", secret: true },
    ],
  },
  {
    value: "webdav",
    label: "WebDAV (a NAS or server)",
    title: "WebDAV",
    fields: [
      { key: "endpoint", label: "Address", placeholder: "https://nas.local:5006" },
      { key: "username", label: "User", secret: true, optional: true },
      { key: "password", label: "Password", secret: true, optional: true },
    ],
  },
  {
    value: "sftp",
    label: "SFTP (a NAS or server)",
    title: "SFTP",
    rootPlaceholder: "Your home folder",
    fields: [
      { key: "endpoint", label: "Address", placeholder: "ssh://nas.local:22" },
      { key: "user", label: "User" },
      {
        key: "key",
        label: "Private key file",
        optional: true,
        placeholder: "The SSH agent's keys",
      },
      { key: "passphrase", label: "Key passphrase", secret: true, optional: true },
      { key: "password", label: "Password", secret: true, optional: true },
    ],
  },
  {
    value: "gdrive",
    label: "Google Drive",
    title: "Google Drive",
    fields: [],
    signIn: true,
    keepsTrash: true,
  },
  {
    value: "onedrive",
    label: "OneDrive",
    title: "OneDrive",
    fields: [],
    signIn: true,
    keepsTrash: true,
  },
  {
    value: "dropbox",
    label: "Dropbox",
    title: "Dropbox",
    fields: [],
    signIn: true,
    keepsTrash: true,
  },
];

export type AddedStorage = Source & { origin: Extract<Source["origin"], { type: "cloud" }> };

export const isStorage = (source: Source): source is AddedStorage => source.origin.type === "cloud";

export const serviceNamed = (service: StorageService): ServiceSpec =>
  services.find((each) => each.value === service) ?? services[0];

/** What removing a place asks first, the same in Settings and in the sidebar. */
export function removalOf(source: Source) {
  if (source.origin.type === "local")
    return {
      title: `Remove ${source.name} from Files?`,
      what: "Only the shortcut goes. The folder and everything in it stay where they are.",
      confirmLabel: "Remove",
    };
  const { title, signIn } = serviceNamed(source.origin.service as StorageService);
  return {
    title: signIn ? `Sign out of ${source.name}?` : `Remove ${source.name}?`,
    what: `It leaves Files, and this computer forgets its sign-in. The files stay in ${title}.`,
    confirmLabel: signIn ? "Sign out" : "Remove",
  };
}
