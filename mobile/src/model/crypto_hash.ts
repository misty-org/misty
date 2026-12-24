/**
 * Pure-TypeScript SHA-256 and BLAKE3 hashing helpers for mobile.
 *
 * SHA-256 uses WebCrypto SubtleCrypto when available and falls back to a pure-TS
 * FIPS 180-4 implementation so it works reliably on React Native Hermes without
 * extra native dependencies. BLAKE3 matches Rust `blake3::hash(bytes).to_hex()`.
 */

import { rotr32, sha256HexSync, toHex } from "@misty/work/hashes/sha256";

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

// --- BLAKE3 (standard 256-bit hash mode) ---

const B3_IV = new Uint32Array([
  0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
  0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
]);

const B3_MSG_PERM = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8] as const;

const B3_CHUNK_LEN = 1024;
const B3_BLOCK_LEN = 64;
const B3_CHUNK_START = 1;
const B3_CHUNK_END = 2;
const B3_PARENT = 4;
const B3_ROOT = 8;

function b3G(state: Uint32Array, a: number, b: number, c: number, d: number, mx: number, my: number) {
  state[a] = (state[a]! + state[b]! + mx) >>> 0;
  state[d] = rotr32(state[d]! ^ state[a]!, 16);
  state[c] = (state[c]! + state[d]!) >>> 0;
  state[b] = rotr32(state[b]! ^ state[c]!, 12);
  state[a] = (state[a]! + state[b]! + my) >>> 0;
  state[d] = rotr32(state[d]! ^ state[a]!, 8);
  state[c] = (state[c]! + state[d]!) >>> 0;
  state[b] = rotr32(state[b]! ^ state[c]!, 7);
}

function b3Round(state: Uint32Array, m: Uint32Array) {
  // Columns
  b3G(state, 0, 4, 8, 12, m[0]!, m[1]!);
  b3G(state, 1, 5, 9, 13, m[2]!, m[3]!);
  b3G(state, 2, 6, 10, 14, m[4]!, m[5]!);
  b3G(state, 3, 7, 11, 15, m[6]!, m[7]!);
  // Diagonals
  b3G(state, 0, 5, 10, 15, m[8]!, m[9]!);
  b3G(state, 1, 6, 11, 12, m[10]!, m[11]!);
  b3G(state, 2, 7, 8, 13, m[12]!, m[13]!);
  b3G(state, 3, 4, 9, 14, m[14]!, m[15]!);
}

function b3Permute(m: Uint32Array): Uint32Array<ArrayBuffer> {
  const next = new Uint32Array(16);
  for (let i = 0; i < 16; i++) {
    next[i] = m[B3_MSG_PERM[i]!]!;
  }
  return next;
}

function b3Compress(
  cv: Uint32Array,
  blockWords: Uint32Array,
  counter: number,
  blockLen: number,
  flags: number,
): Uint32Array {
  const state = new Uint32Array([
    cv[0]!, cv[1]!, cv[2]!, cv[3]!, cv[4]!, cv[5]!, cv[6]!, cv[7]!,
    B3_IV[0]!, B3_IV[1]!, B3_IV[2]!, B3_IV[3]!,
    counter >>> 0,
    Math.floor(counter / 0x100000000) >>> 0,
    blockLen >>> 0,
    flags >>> 0,
  ]);
  let m = new Uint32Array(blockWords);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);
  m = b3Permute(m);
  b3Round(state, m);

  for (let i = 0; i < 8; i++) {
    state[i] = (state[i]! ^ state[i + 8]!) >>> 0;
    state[i + 8] = (state[i + 8]! ^ cv[i]!) >>> 0;
  }
  return state;
}

function wordsFromLittleEndianBytes(bytes: Uint8Array): Uint32Array {
  const words = new Uint32Array(16);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  for (let i = 0; i < 16; i++) {
    words[i] = view.getUint32(i * 4, true);
  }
  return words;
}

type B3Output = {
  inputCv: Uint32Array;
  blockWords: Uint32Array;
  counter: number;
  blockLen: number;
  flags: number;
};

function b3ChainingValue(output: B3Output): Uint32Array {
  return b3Compress(
    output.inputCv,
    output.blockWords,
    output.counter,
    output.blockLen,
    output.flags,
  ).slice(0, 8);
}

function b3RootBytes(output: B3Output): Uint8Array {
  const words = b3Compress(
    output.inputCv,
    output.blockWords,
    0,
    output.blockLen,
    output.flags | B3_ROOT,
  );
  const out = new Uint8Array(32);
  const view = new DataView(out.buffer);
  for (let i = 0; i < 8; i++) {
    view.setUint32(i * 4, words[i]!, true);
  }
  return out;
}

function b3ParentOutput(leftCv: Uint32Array, rightCv: Uint32Array): B3Output {
  const blockWords = new Uint32Array(16);
  blockWords.set(leftCv, 0);
  blockWords.set(rightCv, 8);
  return {
    inputCv: B3_IV,
    blockWords,
    counter: 0,
    blockLen: B3_BLOCK_LEN,
    flags: B3_PARENT,
  };
}

class B3ChunkState {
  cv: Uint32Array = new Uint32Array(B3_IV);
  chunkCounter: number;
  block = new Uint8Array(B3_BLOCK_LEN);
  blockLen = 0;
  blocksCompressed = 0;

  constructor(chunkCounter: number) {
    this.chunkCounter = chunkCounter;
  }

  len(): number {
    return B3_BLOCK_LEN * this.blocksCompressed + this.blockLen;
  }

  startFlag(): number {
    return this.blocksCompressed === 0 ? B3_CHUNK_START : 0;
  }

  update(input: Uint8Array) {
    let offset = 0;
    while (offset < input.length) {
      if (this.blockLen === B3_BLOCK_LEN) {
        const blockWords = wordsFromLittleEndianBytes(this.block);
        this.cv = b3Compress(
          this.cv,
          blockWords,
          this.chunkCounter,
          B3_BLOCK_LEN,
          this.startFlag(),
        ).slice(0, 8);
        this.blocksCompressed += 1;
        this.block.fill(0);
        this.blockLen = 0;
      }
      const want = B3_BLOCK_LEN - this.blockLen;
      const take = Math.min(want, input.length - offset);
      this.block.set(input.subarray(offset, offset + take), this.blockLen);
      this.blockLen += take;
      offset += take;
    }
  }

  output(): B3Output {
    const padded = new Uint8Array(B3_BLOCK_LEN);
    padded.set(this.block.subarray(0, this.blockLen));
    return {
      inputCv: this.cv,
      blockWords: wordsFromLittleEndianBytes(padded),
      counter: this.chunkCounter,
      blockLen: this.blockLen,
      flags: this.startFlag() | B3_CHUNK_END,
    };
  }
}

/** Incremental BLAKE3 hasher matching Rust `blake3::Hasher`. */
export class Blake3Hasher {
  private chunkState = new B3ChunkState(0);
  private cvStack: Uint32Array[] = [];

  private addChunkChainingValue(newCv: Uint32Array, totalChunks: number) {
    let cv = newCv;
    let remaining = totalChunks;
    while ((remaining & 1) === 0) {
      const left = this.cvStack.pop()!;
      cv = b3ChainingValue(b3ParentOutput(left, cv));
      remaining = Math.floor(remaining / 2);
    }
    this.cvStack.push(cv);
  }

  update(input: Uint8Array): this {
    let offset = 0;
    while (offset < input.length) {
      if (this.chunkState.len() === B3_CHUNK_LEN) {
        const chunkCv = b3ChainingValue(this.chunkState.output());
        const totalChunks = this.chunkState.chunkCounter + 1;
        this.addChunkChainingValue(chunkCv, totalChunks);
        this.chunkState = new B3ChunkState(totalChunks);
      }
      const want = B3_CHUNK_LEN - this.chunkState.len();
      const take = Math.min(want, input.length - offset);
      this.chunkState.update(input.subarray(offset, offset + take));
      offset += take;
    }
    return this;
  }

  finalizeHex(): string {
    let output = this.chunkState.output();
    for (let i = this.cvStack.length - 1; i >= 0; i--) {
      output = b3ParentOutput(this.cvStack[i]!, b3ChainingValue(output));
    }
    return toHex(b3RootBytes(output));
  }
}

/** Computes lowercase 64-char hex BLAKE3 digest of `data`. */
export function blake3Hex(data: Uint8Array): string {
  return new Blake3Hasher().update(data).finalizeHex();
}
