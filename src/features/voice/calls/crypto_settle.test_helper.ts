const pending = new Set<Promise<unknown>>();
const subtle = globalThis.crypto.subtle as unknown as Record<string, unknown>;
const tracked = [
  "encrypt",
  "decrypt",
  "importKey",
  "exportKey",
  "deriveKey",
  "deriveBits",
  "digest",
  "sign",
  "verify",
  "generateKey",
  "wrapKey",
  "unwrapKey",
];

for (const name of tracked) {
  const original = subtle[name];
  if (typeof original !== "function" || (original as { tracked?: boolean }).tracked) continue;
  const wrapped = function (this: unknown, ...args: unknown[]) {
    const work = Promise.resolve((original as (...a: unknown[]) => unknown).apply(this, args));
    pending.add(work);
    void work.finally(() => pending.delete(work)).catch(() => undefined);
    return work;
  };
  Object.assign(wrapped, { tracked: true });
  try {
    Object.defineProperty(subtle, name, { configurable: true, writable: true, value: wrapped });
  } catch {
    subtle[name] = wrapped;
  }
}

const tick = () => new Promise((resolve) => setImmediate(resolve));

export async function settleCrypto(quietTicks = 10, limit = 5000) {
  let quiet = 0;
  for (let index = 0; index < limit && quiet < quietTicks; index += 1) {
    if (pending.size) {
      quiet = 0;
      await Promise.allSettled([...pending]);
    } else quiet += 1;
    await tick();
  }
}
