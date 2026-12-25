import { RemoteFilesError } from "@misty/work/files/remote_files";
import { partBytes, type Carrier } from "@misty/work/files/remote_transfers";
import { Directory, File, FileMode, Paths } from "expo-file-system";
import { phoneWord } from "@/shell/this_phone";
import * as engine from "../../modules/session";
import { blake3Hex } from "@/model/crypto_hash";
import { useDeviceTrust } from "@/model/device_trust_store";
import { currentApiBase, server, ServerError } from "@/model/server";

const TRANSFER_LAST_HEADER = "X-Misty-Last";
const TRANSFER_HASH_HEADER = "X-Misty-Hash";

let partSequence = 0;

function partTempFile(transfer: string, part: number): File {
  const dir = new Directory(Paths.cache, "transfer-parts");
  if (!dir.exists) dir.create({ intermediates: true });
  const safeTransfer = transfer.replace(/[^A-Za-z0-9_-]/g, "_");
  return new File(dir, `${safeTransfer}-${part}-${++partSequence}.part`);
}

function asTransferError(cause: unknown): RemoteFilesError {
  if (cause instanceof RemoteFilesError) return cause;
  if (cause instanceof ServerError) {
    if (cause.status === 0 || cause.code === "unreachable") {
      return new RemoteFilesError("connection", cause.message);
    }
    if (cause.status === 404) {
      return new RemoteFilesError(cause.code || "unknown_transfer", cause.message);
    }
    return new RemoteFilesError(cause.code || "failed", cause.message);
  }
  if (cause instanceof engine.NoAnswer) {
    if (cause.why === "unreachable") return new RemoteFilesError("connection", cause.message);
    if (cause.why === "aborted") return new RemoteFilesError("stopped", cause.message);
  }
  const err = cause as { code?: unknown; message?: unknown } | null | undefined;
  return new RemoteFilesError(
    typeof err?.code === "string" && err.code ? err.code : "failed",
    typeof err?.message === "string" ? err.message : "",
  );
}

async function resolveThisDeviceId(): Promise<string> {
  const cached = useDeviceTrust.getState().currentDeviceId;
  if (cached) return cached;
  const identity = await engine.deviceIdentity(currentApiBase());
  if (!identity?.deviceId) {
    throw new RemoteFilesError("failed", `This ${phoneWord}'s device identity isn't available yet.`);
  }
  useDeviceTrust.setState({ currentDeviceId: identity.deviceId });
  return identity.deviceId;
}

async function readSlice(uri: string, at: number, size: number): Promise<Uint8Array<ArrayBuffer>> {
  const file = new File(uri);
  if (size <= 0) return new Uint8Array(new ArrayBuffer(0));
  if (typeof file.open === "function") {
    const handle = file.open(FileMode.ReadOnly);
    try {
      handle.offset = at;
      const read = await handle.readBytes(size);
      const copy = new Uint8Array(new ArrayBuffer(read.byteLength));
      copy.set(read);
      return copy;
    } finally {
      handle.close();
    }
  }
  const all = new Uint8Array(await file.arrayBuffer());
  const slice = all.subarray(at, at + size);
  const copy = new Uint8Array(new ArrayBuffer(slice.byteLength));
  copy.set(slice);
  return copy;
}

async function writePartAtOffset(toUri: string, at: number, chunk: Uint8Array): Promise<void> {
  const target = new File(toUri);
  if (!target.parentDirectory.exists) {
    target.parentDirectory.create({ intermediates: true });
  }
  if (at === 0) {
    await target.write(chunk);
    return;
  }
  // Truncate any bytes past `at` so retried parts never leave trailing stale bytes.
  const existing = target.exists ? new Uint8Array(await target.arrayBuffer()) : new Uint8Array(0);
  const prefixLen = Math.min(existing.byteLength, at);
  const combined = new Uint8Array(at + chunk.byteLength);
  if (prefixLen > 0) combined.set(existing.subarray(0, prefixLen), 0);
  combined.set(chunk, at);
  await target.write(combined);
}

function headerValue(headers: Record<string, string> | undefined, target: string): string | undefined {
  if (!headers) return undefined;
  const lower = target.toLowerCase();
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === lower) return value;
  }
  return undefined;
}

/**
 * Real authenticated file-transfer carrier backed by `/v1/me/files/transfers`
 * (`POST /me/files/transfers`, `PUT/GET /me/files/transfers/{id}/parts/{part}`,
 * `DELETE /me/files/transfers/{id}`) and BLAKE3 integrity hashing.
 */
export const fileTransferCarrier: Carrier = {
  start: async (ends) => {
    try {
      const selfId = ends.from && ends.to ? "" : await resolveThisDeviceId();
      const from = ends.from ?? selfId;
      const to = ends.to ?? selfId;
      const created = await server<{ id: string }>("/me/files/transfers", {
        method: "POST",
        body: JSON.stringify({
          from_device_id: from,
          to_device_id: to,
        }),
      });
      if (!created?.id) {
        throw new RemoteFilesError("failed", "The server did not return a transfer ID.");
      }
      return created.id;
    } catch (cause) {
      throw asTransferError(cause);
    }
  },

  take: async ({ transfer, part, to, at }, moved) => {
    const temp = partTempFile(transfer, part);
    try {
      const path = `/me/files/transfers/${encodeURIComponent(transfer)}/parts/${encodeURIComponent(String(part))}`;
      const answer = await engine.request(currentApiBase(), path, {
        method: "GET",
        saveTo: temp.uri,
        seconds: 120,
      });
      if (answer.status >= 300) {
        const body = answer.body as { code?: string; message?: string } | undefined;
        const code =
          typeof body?.code === "string" && body.code
            ? body.code
            : answer.status === 404
              ? "unknown_transfer"
              : "failed";
        throw new RemoteFilesError(code, typeof body?.message === "string" ? body.message : code);
      }

      const chunk = temp.exists ? new Uint8Array(await temp.arrayBuffer()) : new Uint8Array(0);
      await writePartAtOffset(to, at, chunk);
      moved(chunk.byteLength);

      const responseHeaders = (answer as engine.Answer & { headers?: Record<string, string> }).headers;
      const lastFlag = headerValue(responseHeaders, TRANSFER_LAST_HEADER);
      const headerHash = headerValue(responseHeaders, TRANSFER_HASH_HEADER);
      if (lastFlag === "1" && headerHash) {
        return { size: chunk.byteLength, hash: headerHash.toLowerCase() };
      }
      if (chunk.byteLength < partBytes) {
        const computedHash = await fileTransferCarrier.hash(to);
        return { size: chunk.byteLength, hash: computedHash };
      }
      return { size: chunk.byteLength };
    } catch (cause) {
      throw asTransferError(cause);
    } finally {
      if (temp.exists) {
        try {
          temp.delete();
        } catch {
          // best effort cleanup
        }
      }
    }
  },

  send: async ({ transfer, part, from, at, size, hash }, moved) => {
    try {
      const chunk = await readSlice(from, at, size);
      const headers: Record<string, string> = {
        "Content-Type": "application/octet-stream",
      };
      if (hash) {
        headers[TRANSFER_LAST_HEADER] = "1";
        headers[TRANSFER_HASH_HEADER] = hash;
      }
      await server<void>(
        `/me/files/transfers/${encodeURIComponent(transfer)}/parts/${encodeURIComponent(String(part))}`,
        {
          method: "PUT",
          headers,
          body: chunk,
        },
      );
      moved(chunk.byteLength);
    } catch (cause) {
      throw asTransferError(cause);
    }
  },

  hash: async (fileUri) => {
    const raw = new Uint8Array(await new File(fileUri).arrayBuffer());
    return blake3Hex(raw);
  },

  end: async (transfer) => {
    try {
      await server<void>(`/me/files/transfers/${encodeURIComponent(transfer)}`, {
        method: "DELETE",
      });
    } catch (cause) {
      const error = asTransferError(cause);
      if (error.code === "unknown_transfer") return;
      throw error;
    }
  },
};
