import { typeOfName } from "@misty/work/files/file_kinds";
import { attachmentDownloadPath, attachmentUploadsPath } from "@misty/work/spaces/attachment_paths";
import type { MessageAttachment } from "@misty/work/spaces/message_types";
import { assertUploadLimit } from "@misty/work/spaces/upload_limits";
import { Directory, File, Paths } from "expo-file-system";
import { useCallback, useEffect, useState } from "react";
import * as engine from "../../modules/session";
import { reasonOf } from "./reason";
import { sha256Hex } from "./crypto_hash";
import { currentApiBase, errorFromAnswer, server } from "./server";

/** Where a file is sent, as the server or its file storage names it. */
export type UploadTarget = { url: string; method?: string; headers?: Record<string, string> };

/** Sends bytes to an address that lets them in by itself. Nothing about the account goes with them. */
export async function putBytes(target: UploadTarget, bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  const headers = Object.fromEntries(
    Object.entries(target.headers ?? {}).filter(([name, value]) => value && !/^(host|content-length|connection|origin)$/i.test(name)),
  );
  const answer = await fetch(target.url, { method: target.method || "PUT", headers, body: bytes, credentials: "omit" });
  if (!answer.ok) throw new Error(`The file couldn't be uploaded (${answer.status}). Try again.`);
  return answer.headers.get("etag") ?? "";
}

export async function bytesOf(uri: string): Promise<Uint8Array<ArrayBuffer>> {
  const bytes = new Uint8Array(new ArrayBuffer(new File(uri).size));
  bytes.set(new Uint8Array(await new File(uri).arrayBuffer()));
  return bytes;
}

/** Writes what a path of the server gives into a file. It can answer with the file or with a link to it. */
export async function download(path: string, to: File, seconds = 120) {
  const answer = await engine.request(currentApiBase(), path, { saveTo: to.uri, seconds });
  if (answer.status >= 300) throw errorFromAnswer(answer);
}

/** A file for a message or a task that is still being written. `conversationId` is empty outside a conversation. */
export async function uploadSpaceFile(
  spaceId: string,
  conversationId: string,
  { name, mime, uri }: { name: string; mime: string; uri: string },
): Promise<{ attachment: MessageAttachment; uploadId: string }> {
  const bytes = await bytesOf(uri);
  if (!bytes.byteLength) throw new Error(`${name} is empty.`);
  assertUploadLimit("attachment", bytes.byteLength);
  const started = await server<{
    upload: { id: string };
    transfer: UploadTarget;
    finalize?: { headers?: Record<string, string> };
  }>(attachmentUploadsPath(spaceId), {
    method: "POST",
    body: JSON.stringify({
      filename: name,
      mime_type: mime || typeOfName(name),
      byte_size: bytes.byteLength,
      sha256: await sha256Hex(bytes),
      purpose: "attachment",
      ...(conversationId ? { conversation_id: conversationId } : {}),
    }),
  });
  const path = `${attachmentUploadsPath(spaceId)}/${encodeURIComponent(started.upload.id)}`;
  const given = Object.entries(started.transfer.headers ?? {}).find(([header]) => header.toLowerCase() === "x-misty-library-upload-token");
  const headers = started.finalize?.headers ?? (given ? { "X-Misty-Library-Upload-Token": given[1] } : undefined);
  try {
    await putBytes(started.transfer, bytes);
    const { attachment } = await server<{ attachment?: MessageAttachment }>(`${path}/finalize`, { method: "POST", headers });
    if (!attachment) throw new Error("The server didn't keep the file. Try again.");
    keepHere(attachment.id, uri);
    return { attachment, uploadId: started.upload.id };
  } catch (reason) {
    void server(`${path}/abort`, { method: "POST", headers }).catch(() => undefined);
    throw reason;
  }
}

/** Takes back a file whose message wasn't sent. */
export const discardSpaceFile = (spaceId: string, uploadId: string) =>
  server(`${attachmentUploadsPath(spaceId)}/${encodeURIComponent(uploadId)}/abort`, { method: "POST" });

const folder = () => new Directory(Paths.cache, "attachments");
/** Files this phone has, by attachment. The ones sent from here needn't come back from the server. */
const here = new Map<string, string>();
const coming = new Map<string, Promise<string>>();
const keepHere = (id: string, uri: string) => here.set(id, uri);

const safe = (name: string) => name.replace(/[/\\:\0]/g, "_").replace(/^\.+/, "") || "file";

export const spaceFileHere = (id: string) => {
  const uri = here.get(id);
  return uri && new File(uri).exists ? uri : undefined;
};

/** Brings a file that went with a message or a task onto the phone, once. */
export function fetchSpaceFile(spaceId: string, { id, name }: { id: string; name: string }): Promise<string> {
  const known = spaceFileHere(id);
  if (known) return Promise.resolve(known);
  const asked = coming.get(id);
  if (asked) return asked;
  const work = (async () => {
    const inside = new Directory(folder(), safe(id));
    inside.create({ intermediates: true, idempotent: true });
    const file = new File(inside, safe(name));
    if (!file.exists) await download(attachmentDownloadPath(spaceId, id), file);
    keepHere(id, file.uri);
    return file.uri;
  })().finally(() => coming.delete(id));
  coming.set(id, work);
  return work;
}

/** Forgets every file, as when someone signs out. */
export function forgetSpaceFiles() {
  here.clear();
  if (folder().exists) folder().delete();
}

/** A file on this phone, fetched while it is `wanted`. */
export function useSpaceFile(spaceId: string, file: { id: string; name: string; uri?: string }, wanted = true) {
  const { id, name } = file;
  const [uri, setUri] = useState(file.uri ?? spaceFileHere(id));
  const [problem, setProblem] = useState<string>();
  const load = useCallback(() => {
    let shown = true;
    setProblem(undefined);
    fetchSpaceFile(spaceId, { id, name }).then(
      (got) => shown && setUri(got),
      (reason: unknown) => shown && setProblem(reasonOf(reason)),
    );
    return () => void (shown = false);
  }, [id, name, spaceId]);
  useEffect(() => (wanted && !uri ? load() : undefined), [load, uri, wanted]);
  return { uri, problem, retry: load };
}
