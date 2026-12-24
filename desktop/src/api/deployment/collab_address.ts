import { roomAddressIn } from "@misty/work/realtime/room_wire";
import { nativeAccountFetch } from "@/api/client/native_account_fetch";
import { hasTauriInternals } from "@/shared/platform/tauri";

const ADDRESS_BOUND_MS = 10_000;

const known = new Map<string, string>();
const asking = new Map<string, Promise<string>>();

async function ask(apiBase: string): Promise<string> {
  const url = `${apiBase}/health`;
  const init: RequestInit = { method: "GET", signal: AbortSignal.timeout(ADDRESS_BOUND_MS) };
  const response = hasTauriInternals()
    ? await nativeAccountFetch(url, init)
    : await fetch(url, init);
  const said: unknown = await response.json();
  return roomAddressIn(said) ?? apiBase;
}

export function collabAddress(apiBase: string): Promise<string> {
  const base = apiBase.replace(/\/+$/, "");
  const found = known.get(base);
  if (found) return Promise.resolve(found);
  const pending = asking.get(base);
  if (pending) return pending;
  const next = ask(base)
    .then(
      (address) => {
        known.set(base, address);
        return address;
      },
      () => base,
    )
    .finally(() => asking.delete(base));
  asking.set(base, next);
  return next;
}
