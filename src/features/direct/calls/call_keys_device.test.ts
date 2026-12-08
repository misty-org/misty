import { afterEach, beforeEach, expect, it, vi } from "vitest";

const records = new Map<string, unknown>();
let failWrites = false;

function request<T>(work: () => T) {
  const asked: {
    result?: T;
    error?: Error;
    onsuccess?: () => void;
    onerror?: () => void;
    onupgradeneeded?: () => void;
  } = {};
  queueMicrotask(() => {
    asked.result = work();
    asked.onsuccess?.();
  });
  return asked;
}

const fakeIndexedDb = {
  open: () =>
    request(() => ({
      createObjectStore: () => undefined,
      transaction: () => {
        const transaction: {
          error?: Error;
          oncomplete?: () => void;
          onerror?: () => void;
          objectStore: () => unknown;
        } = {
          objectStore: () => ({
            get: (id: string) => request(() => records.get(id)),
            put: (value: unknown, id: string) => {
              queueMicrotask(() => {
                if (failWrites) {
                  transaction.error = new Error("disk full");
                  transaction.onerror?.();
                  return;
                }
                records.set(id, value);
                transaction.oncomplete?.();
              });
            },
          }),
        };
        return transaction;
      },
    })),
};

const toBase64 = (bytes: Uint8Array) =>
  btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");

async function otherDevice() {
  const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, [
    "deriveKey",
  ]);
  const raw = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  return { privateKey: pair.privateKey, publicKey: toBase64(raw) };
}

async function load() {
  return import("./call_keys");
}

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("indexedDB", fakeIndexedDb);
  records.clear();
  failWrites = false;
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("makes this computer's key once and keeps it", async () => {
  const { deviceCallKey } = await load();
  const first = await deviceCallKey();
  const again = await deviceCallKey();
  expect(again.keyId).toBe(first.keyId);
  expect(first.publicKey).toMatch(/^[A-Za-z0-9_-]+$/);
  expect(records.get("device")).toMatchObject({ keyId: first.keyId });
});

it("uses the key it kept after Misty restarts", async () => {
  const before = await (await load()).deviceCallKey();
  vi.resetModules();
  const after = await (await load()).deviceCallKey();
  expect(after.keyId).toBe(before.keyId);
});

it("makes a fresh key when the last one couldn't be kept", async () => {
  const { deviceCallKey } = await load();
  failWrites = true;
  await expect(deviceCallKey()).rejects.toThrow("disk full");
  failWrites = false;
  const key = await deviceCallKey();
  expect(records.get("device")).toMatchObject({ keyId: key.keyId });
});

it("seals a call key that only the person it was sealed for can open", async () => {
  const { sealCallKey, openCallKeyWith, newCallKey } = await load();
  const ben = await otherDevice();
  const cy = await otherDevice();
  const callKey = newCallKey();
  expect(callKey).toHaveLength(32);
  const sealed = await sealCallKey(callKey, ben.publicKey);
  expect(await openCallKeyWith(ben.privateKey, sealed)).toEqual(callKey);
  await expect(openCallKeyWith(cy.privateKey, sealed)).rejects.toThrow();
  expect(await sealCallKey(callKey, ben.publicKey)).not.toBe(sealed);
});
