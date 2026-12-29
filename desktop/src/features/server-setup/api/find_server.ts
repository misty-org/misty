import type { ServerCapabilities } from "@misty/work/account/server_info";
import { parseServerAddress, serverHost } from "@/features/account";

const answerTimeoutMs = 15_000;

/** Asks an address whether a Misty server answers there, before this device moves to it. */
export async function findServer(
  address: string,
): Promise<{ apiBase: string; server: ServerCapabilities }> {
  const parsed = parseServerAddress(address);
  if ("error" in parsed) throw new Error(parsed.error);
  const { apiBase } = parsed;
  let response: Response;
  try {
    response = await fetch(`${apiBase}/server/capabilities`, {
      credentials: "omit",
      signal: AbortSignal.timeout(answerTimeoutMs),
    });
  } catch {
    throw new Error(
      `Nothing answers at ${serverHost(apiBase)}. Check the address, and that the server is running.`,
    );
  }
  const server: unknown = response.ok ? await response.json().catch(() => null) : null;
  if (!server || typeof server !== "object")
    throw new Error(
      `${serverHost(apiBase)} isn’t a Misty server, or it runs a version this app can’t use.`,
    );
  return { apiBase, server: server as ServerCapabilities };
}
