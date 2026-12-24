import { requireOptionalNativeModule } from "expo";

/** Expo puts the call's name and "Caused by" around what a module says went wrong. People get the module's own words. */
function plain(error: unknown) {
  const own = error instanceof Error && error.message.split(/→ Caused by: /).at(-1)?.trim();
  if (own) (error as Error).message = own;
  return error;
}

type Call = (...given: unknown[]) => unknown;

/** One of this app's own modules, or nothing in a build without it. */
export function nativeModule<Module extends object>(name: string): Module | null {
  const native = requireOptionalNativeModule<Module>(name);
  if (!native) return null;
  const calls = new Map<PropertyKey, Call>();
  // The module itself may not be stood in for, because its properties can be fixed.
  return new Proxy({} as Module, {
    has: (_, key) => key in native,
    get(_, key) {
      const known = calls.get(key);
      if (known) return known;
      const held = Reflect.get(native, key, native) as unknown;
      if (typeof held !== "function") return held;
      const call: Call = (...given) => {
        try {
          const answer = (held as Call).apply(native, given);
          return answer instanceof Promise
            ? answer.catch((error: unknown) => {
                throw plain(error);
              })
            : answer;
        } catch (error) {
          throw plain(error);
        }
      };
      calls.set(key, call);
      return call;
    },
  });
}
