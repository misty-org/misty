/**
 * Misty TypeScript Browser Harness (`@misty/browser-harness`).
 *
 * Wraps `browser-use/browser-harness-js` (MIT) to connect directly to Misty's
 * Rust Scoped CDP Proxy (`MISTY_CDP_WS_URL`) over authenticated loopback WebSocket.
 */
import { listPageTargets, Session, type ConnectOptions } from "../sdk/session.ts";

export { listPageTargets, Session, type ConnectOptions } from "../sdk/session.ts";
export { bindDomains, type Domains, type Transport } from "../sdk/generated.ts";

export interface MistyConnectOptions {
  /** Authenticated WebSocket URL from Misty's Scoped CDP Proxy. Defaults to `process.env.MISTY_CDP_WS_URL`. */
  wsUrl?: string;
  /** Optional targetId to attach to immediately after connecting. */
  targetId?: string;
  /** WebSocket open timeout in ms. Default 5000. */
  timeoutMs?: number;
}

/**
 * Connect a typed `browser-harness-js` CDP `Session` to Misty's embedded CEF browser
 * through Misty's authenticated Scoped CDP Proxy.
 */
export async function connectMistyBrowser(
  options: MistyConnectOptions = {},
): Promise<Session> {
  const wsUrl =
    options.wsUrl ??
    (typeof process !== "undefined" ? process.env.MISTY_CDP_WS_URL : undefined);
  if (!wsUrl) {
    throw new Error(
      "MISTY_CDP_WS_URL is not set. Pass `{ wsUrl }` or run inside a Misty agent session with browser access enabled.",
    );
  }
  const session = new Session();
  const connectOpts: ConnectOptions = {
    wsUrl,
    timeoutMs: options.timeoutMs ?? 5_000,
  };
  await session.connect(connectOpts);

  if (options.targetId) {
    await session.use(options.targetId);
  } else {
    const targets = await listPageTargets(session);
    if (targets.length > 0 && targets[0].targetId) {
      await session.use(targets[0].targetId);
    }
  }
  return session;
}
