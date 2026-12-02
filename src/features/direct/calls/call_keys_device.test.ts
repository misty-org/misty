import { afterEach, beforeEach, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  putCallKey: vi.fn(() => Promise.resolve()),
  dmCallKeys: vi.fn(),
}));
vi.mock("@/features/direct/api", () => ({ directAPI: api }));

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
  const keys = await import("./call_keys");
  const account = await import("@/features/direct/direct_account");
  return { ...keys, account: account.useDirectAccount };
}

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("indexedDB", fakeIndexedDb);
  records.clear();
  failWrites = false;
  api.putCallKey.mockReset().mockResolvedValue(undefined);
  api.dmCallKeys.mockReset();
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("makes this computer's key once, keeps it, and tells the server its public half once", async () => {
  const { deviceCallKey, account } = await load();
  account.setState({ userId: "ana" });
  const first = await deviceCallKey();
  const again = await deviceCallKey();
  expect(again.keyId).toBe(first.keyId);
  expect(first.publicKey).toMatch(/^[A-Za-z0-9_-]+$/);
  expect(api.putCallKey).toHaveBeenCalledTimes(1);
  expect(api.putCallKey).toHaveBeenCalledWith(first.keyId, first.publicKey);
  expect(records.get("device")).toMatchObject({ keyId: first.keyId });
});

it("uses the key it kept after Misty restarts", async () => {
  const before = await (await load()).deviceCallKey();
  vi.resetModules();
  const after = await (await load()).deviceCallKey();
  expect(after.keyId).toBe(before.keyId);
  expect(api.putCallKey).toHaveBeenCalledTimes(2);
});

it("tells the server again once asked to forget, and when someone else signs in", async () => {
  const { deviceCallKey, forgetPublishedCallKey, account } = await load();
  account.setState({ userId: "ana" });
  const key = await deviceCallKey();
  forgetPublishedCallKey();
  await deviceCallKey();
  expect(api.putCallKey).toHaveBeenCalledTimes(2);

  account.setState({ userId: "ben" });
  await vi.waitFor(() => expect(api.putCallKey).toHaveBeenCalledTimes(3));
  expect(api.putCallKey).toHaveBeenLastCalledWith(key.keyId, key.publicKey);
  account.setState({ userId: undefined });
  await deviceCallKey();
  expect(api.putCallKey).toHaveBeenCalledTimes(4);
});

it("tries publishing again when the server didn't take the key", async () => {
  const { deviceCallKey } = await load();
  api.putCallKey.mockRejectedValueOnce(new Error("offline"));
  await expect(deviceCallKey()).rejects.toThrow("offline");
  await deviceCallKey();
  expect(api.putCallKey).toHaveBeenCalledTimes(2);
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

it("seals a new call's key for each of a DM's other devices, never its own", async () => {
  const { sealForDm, openCallKeyWith, deviceCallKey } = await load();
  const own = await deviceCallKey();
  const ben = await otherDevice();
  const cy = await otherDevice();
  api.dmCallKeys.mockResolvedValue([
    { user_id: "ana", key_id: own.keyId, public_key: own.publicKey },
    { user_id: "ben", key_id: "kb", public_key: ben.publicKey },
    { user_id: "cy", key_id: "kc", public_key: cy.publicKey },
  ]);
  const { callKey, sealedKeys, senderKeyId } = await sealForDm("dm_1");
  expect(api.dmCallKeys).toHaveBeenCalledWith("dm_1");
  expect(senderKeyId).toBe(own.keyId);
  expect(Object.keys(sealedKeys).sort()).toEqual(["kb", "kc"]);
  expect(await openCallKeyWith(ben.privateKey, sealedKeys.kb)).toEqual(callKey);
  expect(await openCallKeyWith(cy.privateKey, sealedKeys.kc)).toEqual(callKey);
});

it("opens a ring's key only when it was sealed for this computer", async () => {
  const { openRingKey, sealCallKey, deviceCallKey, newCallKey } = await load();
  const own = await deviceCallKey();
  const callKey = newCallKey();
  const sealed = await sealCallKey(callKey, own.publicKey);
  expect(await openRingKey({ [own.keyId]: sealed })).toEqual(callKey);
  expect(await openRingKey({ elsewhere: sealed })).toBeUndefined();
  expect(await openRingKey(undefined)).toBeUndefined();
});
