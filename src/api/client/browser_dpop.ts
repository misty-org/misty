import {
  asksForNewNonce,
  makeProofKeyPair,
  proofKeyFrom,
  proofNonce,
  signProof,
  type ProofKey,
} from "./dpop_proof";

const databaseName = "misty-dpop";
const storeName = "keys";
const keys = new Map<string, Promise<ProofKey>>();
const nonces = new Map<string, string>();

function openDatabase(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const request = indexedDB.open(databaseName, 1);
      request.onupgradeneeded = () => request.result.createObjectStore(storeName);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => resolve(null);
      request.onblocked = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

function storeRequest<T>(
  mode: IDBTransactionMode,
  run: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T | undefined> {
  return openDatabase().then(
    (database) =>
      new Promise<T | undefined>((resolve) => {
        if (!database) return resolve(undefined);
        try {
          const request = run(database.transaction(storeName, mode).objectStore(storeName));
          request.onsuccess = () => {
            database.close();
            resolve(request.result);
          };
          request.onerror = () => {
            database.close();
            resolve(undefined);
          };
        } catch {
          database.close();
          resolve(undefined);
        }
      }),
  );
}

function isKeyPair(value: unknown): value is CryptoKeyPair {
  return (
    typeof value === "object" &&
    value !== null &&
    "privateKey" in value &&
    "publicKey" in value &&
    (value as CryptoKeyPair).privateKey?.type === "private"
  );
}

async function makeKey(origin: string): Promise<ProofKey> {
  const pair = await makeProofKeyPair();
  await storeRequest("readwrite", (store) => store.put(pair, origin));
  return proofKeyFrom(pair);
}

async function loadKey(origin: string): Promise<ProofKey> {
  const saved = await storeRequest("readonly", (store) => store.get(origin));
  return isKeyPair(saved) ? proofKeyFrom(saved) : makeKey(origin);
}

function originOf(url: string): string {
  return new URL(url).origin;
}

function keyFor(origin: string): Promise<ProofKey> {
  let key = keys.get(origin);
  if (!key) {
    key = loadKey(origin);
    keys.set(origin, key);
    key.catch(() => keys.delete(origin));
  }
  return key;
}

export async function renewBrowserProofKey(base: string): Promise<void> {
  const origin = originOf(base);
  const key = makeKey(origin);
  keys.set(origin, key);
  nonces.delete(origin);
  await key;
}

export async function forgetBrowserProofKey(base: string): Promise<void> {
  const origin = originOf(base);
  keys.delete(origin);
  nonces.delete(origin);
  await storeRequest("readwrite", (store) => store.delete(origin));
}

function canResend(body: BodyInit | null | undefined): boolean {
  return !(typeof ReadableStream !== "undefined" && body instanceof ReadableStream);
}

export async function browserProofFetch(
  input: RequestInfo | URL,
  init: RequestInit,
  send: (input: RequestInfo | URL, init: RequestInit) => Promise<Response>,
): Promise<Response> {
  const request = input instanceof Request ? input : null;
  const url = request ? request.url : input instanceof URL ? input.href : String(input);
  const origin = originOf(url);
  const method = init.method ?? request?.method ?? "GET";
  const key = await keyFor(origin);
  const attempt = async (nonce: string | undefined) => {
    const headers = new Headers(init.headers ?? request?.headers);
    headers.set("DPoP", await signProof(key, method, url, { nonce }));
    const response = await send(request ? request.clone() : input, { ...init, headers });
    const next = proofNonce(response);
    if (next) nonces.set(origin, next);
    return response;
  };
  const sent = nonces.get(origin);
  const response = await attempt(sent);
  const next = proofNonce(response);
  if (!asksForNewNonce(response) || !next || next === sent || !canResend(init.body))
    return response;
  await response.body?.cancel();
  return attempt(next);
}
