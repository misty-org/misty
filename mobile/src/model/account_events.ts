import { AppState } from "react-native";
import * as engine from "../../modules/session";
import { useAccount } from "./account_store";
import { currentApiBase } from "./server";

export type AccountEvent = engine.AccountStreamEvent;

const listeners = new Set<(event: AccountEvent) => void>();

/** Something about the account changed, such as a conversation, a Bot or the calendar. */
export function onAccountEvent(listener: (event: AccountEvent) => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** Anything may have changed: the phone was away, or more happened than the server could tell. */
export const isReset = (event: AccountEvent) => event.topic === "reset";

export const tellAccountEvent = (event: AccountEvent) => listeners.forEach((listener) => listener(event));

const WAIT_SECONDS = 25;
const LONGEST_WAIT_MS = 15_000;

/** Listens to the account's events until the answer is called. */
export function startAccountEvents(): () => void {
  let active = true;
  let asking = new AbortController();
  let again: (() => void) | undefined;
  let failures = 0;

  const rest = (ms: number) =>
    new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, ms);
      again = () => {
        clearTimeout(timer);
        resolve();
      };
    });

  const listen = async () => {
    while (active) {
      asking = new AbortController();
      try {
        const { events, ended } = await engine.pollEvents(currentApiBase(), WAIT_SECONDS, asking.signal);
        if (!active) return;
        if (ended) {
          if (useAccount.getState().account) useAccount.setState({ stop: "expired" });
          return;
        }
        failures = 0;
        events.forEach(tellAccountEvent);
      } catch {
        if (active) await rest(Math.min(LONGEST_WAIT_MS, 1000 * 2 ** failures++));
      }
    }
  };
  if (engine.hasEngine) void listen();

  // Coming back to the app asks at once instead of waiting out a pause.
  const watching = AppState.addEventListener("change", (state) => {
    if (state !== "active") return;
    failures = 0;
    again?.();
  });
  return () => {
    active = false;
    watching.remove();
    asking.abort();
    again?.();
  };
}
