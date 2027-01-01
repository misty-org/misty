import { File } from "expo-file-system";
import { launchImageLibraryAsync, UIImagePickerPreferredAssetRepresentationMode } from "expo-image-picker";
import { checkAttachment, uploadAttachment, type QueuedAttachment } from "@misty/agent-kit/host/queuedMessages";
import { create } from "zustand";
import { sha256Hex } from "./cryptoHash";
import { server } from "./server";
import { bytesOf, discardSpaceFile, uploadSpaceFile } from "./spaceFiles";
import { newId } from "./turnEvents";

/** A file that goes with a message that is still being written. */
export type DraftFile = {
  id: string;
  name: string;
  mime: string;
  size: number;
  uri: string;
  state: "uploading" | "ready" | "failed";
  problem?: string;
  /** Set once the server has it, for a message to an agent. */
  sent?: QueuedAttachment;
  /** The same for something in a Space. */
  space?: Awaited<ReturnType<typeof uploadSpaceFile>>;
  /** Where it goes. Left out for a message to an agent. */
  to?: SpacePlace;
};

/** A chat or a task's Space. `conversationId` is empty where there is no conversation. */
export type SpacePlace = { spaceId: string; conversationId: string };

type Picked = Pick<DraftFile, "name" | "mime" | "size" | "uri">;

/** Uploads a file to the authenticated server ahead of the message that references it. */
async function upload({ name, mime, size, uri }: DraftFile): Promise<QueuedAttachment> {
  checkAttachment({ name, size });
  const bytes = await bytesOf(uri);
  const sha256 = await sha256Hex(bytes);
  return uploadAttachment(server, { name, mime, sha256, bytes });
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
  add: (draft: string, picked: readonly Picked[], to?: SpacePlace) => void;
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
      if (file.to) {
        const space = await uploadSpaceFile(file.to.spaceId, file.to.conversationId, file);
        // It was taken off while it was on its way.
        if (!get().byDraft[draft]?.some((item) => item.id === file.id)) return void discardSpaceFile(file.to.spaceId, space.uploadId).catch(() => undefined);
        change(draft, file.id, { state: "ready", space });
      } else change(draft, file.id, { state: "ready", sent: await upload(file) });
    } catch (reason) {
      change(draft, file.id, { state: "failed", problem: reason instanceof Error ? reason.message : String(reason) });
    }
  };
  return {
    byDraft: {},
    add: (draft, picked, to) => {
      const files = picked.map((file): DraftFile => ({ ...file, id: newId(), state: "uploading", to }));
      set(({ byDraft }) => ({ byDraft: { ...byDraft, [draft]: [...(byDraft[draft] ?? []), ...files] } }));
      for (const file of files) void send(draft, file);
    },
    retry: (draft, id) => {
      const file = get().byDraft[draft]?.find((item) => item.id === id);
      if (!file) return;
      change(draft, id, { state: "uploading", problem: undefined });
      void send(draft, file);
    },
    remove: (draft, id) => {
      const file = get().byDraft[draft]?.find((item) => item.id === id);
      if (file?.to && file.space) void discardSpaceFile(file.to.spaceId, file.space.uploadId).catch(() => undefined);
      set(({ byDraft }) => ({ byDraft: { ...byDraft, [draft]: (byDraft[draft] ?? []).filter((item) => item.id !== id) } }));
    },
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
