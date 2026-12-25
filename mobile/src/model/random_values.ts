type Random = { getRandomValues?: (bytes: Uint8Array) => Uint8Array; randomUUID?: () => string };
const phone = globalThis as unknown as { crypto?: Random; expo?: { uuidv4?: () => string } };

/** A UUID made of the phone system's own secure random numbers. */
const systemUuid = () => {
  const made = phone.expo?.uuidv4?.();
  // Guessable numbers would be worse than none.
  if (!made) throw new Error("This device couldn't make a random number. Restart Misty.");
  return made.toLowerCase();
};

// React Native has no secure random numbers of its own, and requests to computers are named with them.
const random = (phone.crypto ??= {});
if (typeof random.getRandomValues !== "function")
  random.getRandomValues = (bytes) => {
    let at = 0;
    while (at < bytes.length) {
      const hex = systemUuid().replace(/-/g, "");
      for (let index = 0; index < 16 && at < bytes.length; index += 1)
        // These two hold a UUID's version, so they aren't random.
        if (index !== 6 && index !== 8) bytes[at++] = parseInt(hex.slice(index * 2, index * 2 + 2), 16);
    }
    return bytes;
  };
if (typeof random.randomUUID !== "function") random.randomUUID = systemUuid;

export {};
