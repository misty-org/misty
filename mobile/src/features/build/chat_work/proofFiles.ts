import { proofPicture, type ProofPicture } from "@misty/agent-kit/build/proof";
import { Directory, File, Paths } from "expo-file-system";

const folder = () => new Directory(Paths.cache, "proof");

const endings: Record<string, string> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/webp": "webp",
  "image/gif": "gif",
  "video/mp4": "mp4",
  "video/quicktime": "mov",
  "video/webm": "webm",
};
export const proofFileName = ({ kind, type }: ProofPicture) => `proof.${endings[type] ?? (kind === "video" ? "mp4" : "png")}`;

const safe = (id: string) => id.replace(/[^\w-]/g, "_");
const coming = new Map<string, Promise<string>>();

/** Brings a picture or a recording onto the phone, once. It comes in parts, which go straight into the file. */
export function fetchProofFile(conversation: string, picture: ProofPicture, computerId: string): Promise<string> {
  const key = `${computerId} ${conversation} ${picture.id}`;
  const asked = coming.get(key);
  if (asked) return asked;
  const work = (async () => {
    const inside = new Directory(folder(), safe(conversation), safe(picture.id));
    const done = new File(inside, proofFileName(picture));
    if (done.exists && done.size === picture.bytes) return done.uri;
    inside.create({ intermediates: true, idempotent: true });
    if (done.exists) done.delete();
    let offset: number | null = 0;
    while (offset !== null) {
      const part: { data: string; next: number | null } = await proofPicture({ conversation, picture_id: picture.id, offset }, computerId);
      await done.write(part.data, { encoding: "base64", append: offset > 0 });
      offset = part.next;
    }
    return done.uri;
  })().finally(() => coming.delete(key));
  coming.set(key, work);
  return work;
}

/** Forgets every one, as when someone signs out. */
export function forgetProofFiles() {
  if (folder().exists) folder().delete();
}
