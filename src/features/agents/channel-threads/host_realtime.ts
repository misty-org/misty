import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { hasTauriInternals } from "@/shared/platform/tauri";

export interface HostThreadPlace {
  spaceId: string;
  channelId: string;
  threadId: string;
}

let connection: string | null = null;
let watching = false;

export function hostConnectionId(): string | null {
  return connection;
}

export function watchHostRealtime(handlers: {
  changed(current: string | null, previous: string | null): void;
  leaseLost(place: HostThreadPlace): void;
  message(frame: Record<string, unknown>): void;
}) {
  if (watching || !hasTauriInternals()) return;
  watching = true;
  const take = (next: string | null) => {
    const previous = connection;
    connection = next;
    if (previous !== next) handlers.changed(next, previous);
  };
  void listen<{ connectionId?: string | null }>("misty://host-realtime", ({ payload }) =>
    take(typeof payload.connectionId === "string" ? payload.connectionId : null),
  ).catch(() => undefined);
  void listen<HostThreadPlace>("misty://host-lease-lost", ({ payload }) =>
    handlers.leaseLost(payload),
  ).catch(() => undefined);
  void listen<Record<string, unknown>>("misty://host-realtime-message", ({ payload }) =>
    handlers.message(payload),
  ).catch(() => undefined);
  void invoke<string | null>("host_realtime_connection")
    .then((id) => {
      if (connection === null && typeof id === "string") take(id);
    })
    .catch(() => undefined);
}

export function sendThroughHost(frame: Record<string, unknown>): Promise<void> {
  return invoke("host_realtime_send", { text: JSON.stringify(frame) });
}

export function holdThroughHost(place: HostThreadPlace, runId: string): Promise<void> {
  return invoke("host_lease_hold", { ...place, runId });
}

export function releaseThroughHost(place: HostThreadPlace): Promise<void> {
  return invoke("host_lease_release", { ...place });
}

export async function storeTurnThroughHost<T>(
  place: HostThreadPlace,
  payload: Record<string, unknown>,
  turnId?: string,
): Promise<T> {
  const raw = await invoke<string>("host_turn_store", {
    spaceId: place.spaceId,
    channelId: place.channelId,
    threadId: place.threadId,
    turnId: turnId ?? null,
    bodyJson: JSON.stringify(payload),
  });
  return JSON.parse(raw) as T;
}
