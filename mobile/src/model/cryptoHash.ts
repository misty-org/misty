/**
 * SHA-256 for mobile. It uses WebCrypto SubtleCrypto when available and falls back to a pure-TS
 * FIPS 180-4 implementation so it works reliably on React Native Hermes without extra native
 * dependencies.
 */

import { sha256HexSync, toHex } from "@misty/work/hashes/sha256";

export { sha256HexSync };

/** Computes lowercase hex SHA-256 of `data`. */
export async function sha256Hex(data: Uint8Array): Promise<string> {
  const subtle = globalThis.crypto?.subtle;
  if (subtle) {
    const copy = new Uint8Array(data.byteLength);
    copy.set(data);
    const digest = await subtle.digest("SHA-256", copy);
    return toHex(new Uint8Array(digest));
  }
  return sha256HexSync(data);
}
