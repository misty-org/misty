/**
 * Misty TypeScript Browser Harness (`@misty/agent-kit/browser`).
 *
 * Wraps `browser-use/browser-harness-js` (MIT) to connect to Misty's scoped,
 * zero-port Unix-domain CDP bridge (`MISTY_CDP_SOCKET`), or falls back to a
 * WebSocket URL (`MISTY_CDP_WS_URL`).
 */
import { listPageTargets, Session, type ConnectOptions } from "../sdk/session.ts";

export { listPageTargets, Session, type ConnectOptions } from "../sdk/session.ts";
export { bindDomains, type Domains, type Transport } from "../sdk/generated.ts";

export interface MistyConnectOptions {
  /** Path to Misty's private Unix-domain CDP bridge socket. Defaults to `process.env.MISTY_CDP_SOCKET`. */
  socketPath?: string;
  /** Optional WebSocket debugging URL fallback. Defaults to `process.env.MISTY_CDP_WS_URL`. */
  wsUrl?: string;
  /** Optional targetId to attach to immediately after connecting. */
  targetId?: string;
  /** Connect timeout in ms. Default 5000. */
  timeoutMs?: number;
}

/**
 * Connect a typed `browser-harness-js` CDP `Session` to a Misty agent/Bot tab.
 */
export async function connectMistyBrowser(
  options: MistyConnectOptions = {},
): Promise<Session> {
  const socketPath =
    options.socketPath ??
    (typeof process !== "undefined" ? process.env.MISTY_CDP_SOCKET : undefined);
  const wsUrl =
    options.wsUrl ??
    (typeof process !== "undefined" ? process.env.MISTY_CDP_WS_URL : undefined);

  if (!socketPath && !wsUrl) {
    throw new Error(
      "MISTY_CDP_SOCKET (or MISTY_CDP_WS_URL) is not set. Start a bridge with `browser_cdp_bridge_start` or pass `{ socketPath }`.",
    );
  }

  const session = new Session();
  const connectOpts: ConnectOptions = socketPath
    ? { socketPath, timeoutMs: options.timeoutMs ?? 5_000 }
    : { wsUrl, timeoutMs: options.timeoutMs ?? 5_000 };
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
