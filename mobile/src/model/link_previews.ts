import { File } from "expo-file-system";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { readLinkPreview, type LinkPreview } from "../../modules/session/link_preview";
import { accountFolder } from "./account_folder";
import { sha256HexSync } from "./crypto_hash";
import { keptOnPhone } from "./kept";

export type { LinkPreview };

type Setting = { on: boolean; setOn: (on: boolean) => void };

/** Whether this phone asks the pages behind links about themselves. */
export const useLinkCards = create<Setting>()(
  persist((set) => ({ on: true, setOn: (on) => set({ on }) }), {
    name: "link-cards",
    storage: keptOnPhone<Pick<Setting, "on">>(),
    partialize: ({ on }) => ({ on }),
  }),
);

const day = 24 * 3_600_000;
const most = 300;
const folder = () => accountFolder("links");
const known = new Map<string, LinkPreview | null>();
const asking = new Map<string, Promise<LinkPreview | null>>();

function kept(file: File): LinkPreview | null | undefined {
  try {
    if (!file.exists) return undefined;
    const { at, preview } = JSON.parse(file.textSync()) as { at: number; preview: LinkPreview | null };
    return Date.now() - at < (preview ? 7 : 1) * day ? preview : undefined;
  } catch {
    return undefined;
  }
}

function keep(file: File, preview: LinkPreview | null) {
  try {
    const all = folder();
    all.create({ intermediates: true, idempotent: true });
    const files = all.list().filter((item): item is File => item instanceof File);
    if (files.length >= most)
      for (const old of files.sort((a, b) => (a.modificationTime ?? 0) - (b.modificationTime ?? 0)).slice(0, files.length - most + 50)) old.delete();
    file.writeSync(JSON.stringify({ at: Date.now(), preview }));
  } catch (error) {
    console.warn("A link's card couldn't be kept", error);
  }
}

async function read(url: string) {
  const file = new File(folder(), `${sha256HexSync(new TextEncoder().encode(url))}.json`);
  const before = kept(file);
  if (before !== undefined) return before;
  const preview = await readLinkPreview(url);
  keep(file, preview);
  return preview;
}

export const knownPreview = (url: string) => known.get(url);

/** What the page behind a link says about itself. Null when it says nothing or can't be reached. */
export function previewOf(url: string): Promise<LinkPreview | null> {
  const already = asking.get(url);
  if (already) return already;
  const asked = read(url)
    .then((preview) => {
      known.set(url, preview);
      return preview;
    })
    .catch(() => null)
    .finally(() => asking.delete(url));
  asking.set(url, asked);
  return asked;
}

/** The links someone was sent say who they are, so they go with the account. */
export function forgetLinkPreviews() {
  known.clear();
  const all = folder();
  if (all.exists) all.delete();
}
