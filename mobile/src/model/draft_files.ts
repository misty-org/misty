import { File } from "expo-file-system";
import { launchImageLibraryAsync, UIImagePickerPreferredAssetRepresentationMode } from "expo-image-picker";
import { largestAttachment, type QueuedAttachment } from "@misty/work/host/queued_messages";
import { create } from "zustand";
import { newId } from "./turn_events";

/** A file that goes with a message that is still being written. */
export type DraftFile = {
  id: string;
  name: string;
  mime: string;
  size: number;
  uri: string;
  state: "uploading" | "ready" | "failed";
  problem?: string;
  /** Set once the server has it. */
  sent?: QueuedAttachment;
};

type Picked = Pick<DraftFile, "name" | "mime" | "size" | "uri">;

/** Hands a file to the server ahead of its message. The samples only wait a moment. */
async function upload({ name, mime, size }: DraftFile): Promise<QueuedAttachment> {
  if (!size) throw new Error(`${name} is empty.`);
  if (size > largestAttachment) throw new Error(`${name} is larger than 10 MB.`);
  await new Promise((done) => setTimeout(done, 700));
  return { id: newId(), name, mime, sha256: "" };
}

/** A file the server already has, such as one of a message that is edited. */
export const fileOfSent = (sent: QueuedAttachment): DraftFile => ({
  id: sent.id,
  name: sent.name,
  mime: sent.mime,
  size: 0,
  uri: "",
  state: "ready",
  sent,
});

type Files = {
  byDraft: Record<string, DraftFile[]>;
  add: (draft: string, picked: readonly Picked[]) => void;
  retry: (draft: string, id: string) => void;
  remove: (draft: string, id: string) => void;
  /** Replaces a draft's files, such as with those of a message that is edited. */
  put: (draft: string, files: DraftFile[]) => void;
};

export const useDraftFiles = create<Files>((set, get) => {
  const change = (draft: string, id: string, next: Partial<DraftFile>) =>
    set(({ byDraft }) => ({
      byDraft: { ...byDraft, [draft]: (byDraft[draft] ?? []).map((file) => (file.id === id ? { ...file, ...next } : file)) },
    }));
  const send = async (draft: string, file: DraftFile) => {
    try {
      change(draft, file.id, { state: "ready", sent: await upload(file) });
    } catch (reason) {
      change(draft, file.id, { state: "failed", problem: reason instanceof Error ? reason.message : String(reason) });
    }
  };
  return {
    byDraft: {},
    add: (draft, picked) => {
      const files = picked.map((file): DraftFile => ({ ...file, id: newId(), state: "uploading" }));
      set(({ byDraft }) => ({ byDraft: { ...byDraft, [draft]: [...(byDraft[draft] ?? []), ...files] } }));
      for (const file of files) void send(draft, file);
    },
    retry: (draft, id) => {
      const file = get().byDraft[draft]?.find((item) => item.id === id);
      if (!file) return;
      change(draft, id, { state: "uploading", problem: undefined });
      void send(draft, file);
    },
    remove: (draft, id) =>
      set(({ byDraft }) => ({ byDraft: { ...byDraft, [draft]: (byDraft[draft] ?? []).filter((file) => file.id !== id) } })),
    put: (draft, files) => set(({ byDraft }) => ({ byDraft: { ...byDraft, [draft]: files } })),
  };
});

/** Photos the person picks. iOS shows its own picker, so the app never sees the rest. */
export async function pickPhotos(): Promise<Picked[]> {
  const { canceled, assets } = await launchImageLibraryAsync({
    mediaTypes: ["images"],
    allowsMultipleSelection: true,
    selectionLimit: 10,
    quality: 0.9,
    exif: false,
    preferredAssetRepresentationMode: UIImagePickerPreferredAssetRepresentationMode.Compatible,
  });
  if (canceled) return [];
  return assets.map(({ uri, fileName, mimeType, fileSize }, index) => ({
    uri,
    name: fileName ?? `Photo ${index + 1}.jpg`,
    mime: mimeType ?? "image/jpeg",
    size: fileSize ?? new File(uri).size,
  }));
}

export async function pickFiles(): Promise<Picked[]> {
  const picked = await File.pickFileAsync({ multipleFiles: true });
  if (picked.canceled) return [];
  return picked.result.map((file) => ({
    uri: file.uri,
    name: file.name,
    mime: file.type || "application/octet-stream",
    size: file.size,
  }));
}
